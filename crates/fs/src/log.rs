//! The log. It holds all files and folders as records, and one checked unit at its end makes
//! each change valid. When it is long, what still counts moves to a new one.

use crate::unit::{EMPTY_UNIT, Map, NONE, Unit, copy, word};
use crate::{DiskError, Error, File, Fs, MAX_CHANGES, MAX_EXTENTS, MAX_NAME, Result, Volume};

const MAGIC: u32 = u32::from_le_bytes(*b"AUFS");
const VERSION: u8 = 1;
/// The part of a log's first unit that says what the volume is.
const HEAD: usize = 32;
/// At the end of a log unit's content: the number of the next block, only in the last unit of a
/// block, and whether a change ends here.
const LINK: usize = 3;
const NO_LINK: u32 = 0xFFFF;

/// What a record says. Zero is only padding.
pub const FILE: u32 = 1;
pub const FOLDER: u32 = 2;
const REMOVED: u32 = 3;
/// A reader may skip records from here on.
const OPTIONAL: u32 = 0x80;

/// The valid log.
pub struct Log {
    pub first: u32,
    generation: u32,
    /// Where the next unit goes, or `NONE` if the log has to move first.
    end: u32,
    /// How many units it has, and how many of them came with the last move.
    pub units: u32,
    base: u32,
    /// A unit that a cut left half written.
    torn: u32,
    /// The files that changed since the last move, the newest last.
    changed: [u16; MAX_CHANGES],
    changes: usize,
}

impl Log {
    pub const EMPTY: Self = Self {
        first: NONE,
        generation: 0,
        end: NONE,
        units: 0,
        base: 0,
        torn: NONE,
        changed: [0; MAX_CHANGES],
        changes: 0,
    };
}

/// The unit of a log that is being filled.
pub struct Writer {
    at: u32,
    length: usize,
    generation: u32,
    units: u32,
    pub unit: Unit,
}

impl Writer {
    pub const EMPTY: Self = Self {
        at: NONE,
        length: 0,
        generation: 0,
        units: 0,
        unit: EMPTY_UNIT,
    };
}

/// A position in the log.
#[derive(Clone, Copy)]
pub struct Position {
    at: u32,
    byte: usize,
    /// How many units of the log are before it. This also ends every walk.
    units: u32,
}

/// Walks over the records that count.
pub struct Cursor {
    position: Position,
    /// How many records came since the last move of the log.
    changes: usize,
}

/// The start of a record. Behind it are the name, the extents and the tail.
#[derive(Clone, Copy)]
pub struct Record {
    words: [u32; 3],
    pub rest: Position,
}

impl Record {
    pub fn new(kind: u32, name: usize, id: u32, parent: u32, length: usize, size: u32) -> [u32; 3] {
        [
            kind | (name as u32) << 8 | id << 16,
            parent | (length as u32) << 16,
            size,
        ]
    }
    pub fn kind(&self) -> u32 {
        self.words[0] & 0xFF
    }
    pub fn name(&self) -> usize {
        self.words[0] as usize >> 8 & 0xFF
    }
    pub fn id(&self) -> u32 {
        self.words[0] >> 16
    }
    pub fn parent(&self) -> u32 {
        self.words[1] & 0xFFFF
    }
    fn length(&self) -> usize {
        self.words[1] as usize >> 16
    }
    pub fn size(&self) -> u32 {
        self.words[2]
    }
}

/// The rows of blocks of a file, each as its first block and, 16 bits higher, how many.
#[derive(Clone, Copy)]
pub struct Extents {
    pub count: usize,
    pub rows: [u32; MAX_EXTENTS],
}

impl Extents {
    pub const EMPTY: Self = Self {
        count: 0,
        rows: [0; MAX_EXTENTS],
    };

    pub fn rows(&self) -> &[u32] {
        self.rows.get(..self.count).unwrap_or(&[])
    }

    /// The last block, or `NONE`.
    pub fn last(&self) -> u32 {
        let row = self.rows().last();
        row.map_or(NONE, |row| (row & 0xFFFF) + (row >> 16) - 1)
    }

    pub fn each(&self, mut f: impl FnMut(u32)) {
        for row in self.rows() {
            let first = row & 0xFFFF;
            (first..first + (row >> 16)).for_each(&mut f);
        }
    }

    /// Adds a block behind the last one. Returns whether there was a place for it.
    pub fn push(&mut self, block: u32) -> bool {
        if self.last() == block.wrapping_sub(1)
            && let Some(row) = self.last_row()
        {
            *row += 1 << 16;
            return true;
        }
        self.count += 1;
        let row = self.last_row();
        row.map(|row| *row = block | 1 << 16).is_some()
    }

    /// Takes the last block away.
    pub fn pop(&mut self) {
        if let Some(row) = self.last_row() {
            *row -= 1 << 16;
            if *row >> 16 == 0 {
                self.count -= 1;
            }
        }
    }

    fn last_row(&mut self) -> Option<&mut u32> {
        self.rows.get_mut(self.count.wrapping_sub(1))
    }
}

impl Fs {
    /// The blocks of the log, also one that has nothing in it yet.
    pub(crate) fn log_blocks(&self) -> u32 {
        let log = &self.log;
        (log.units + u32::from(log.end != NONE)).div_ceil(self.units.per_block())
    }

    pub(crate) fn free(&self) -> u32 {
        let blocks = 0..self.units.blocks;
        blocks.filter(|&b| !self.used.has(b)).count() as u32
    }

    /// The blocks that files cannot have, so that a full volume can still delete.
    pub(crate) fn kept_back(&self) -> u32 {
        self.log_blocks() + 1
    }
}

impl Volume<'_> {
    // --- Reading ---

    pub(crate) fn records(&self) -> Cursor {
        let position = Position {
            at: self.fs.log.first,
            byte: HEAD,
            units: 0,
        };
        Cursor {
            position,
            changes: 0,
        }
    }

    /// How many bytes of records this unit of a log can hold.
    fn room(&self, at: u32) -> usize {
        let units = &self.fs.units;
        units.content() - if units.is_last(at) { LINK } else { 1 }
    }

    /// The unit that follows the one in the buffer.
    fn after(&self, at: u32) -> u32 {
        let units = &self.fs.units;
        if !units.is_last(at) {
            return at + 1;
        }
        match word(&units.buf, units.content() - LINK) & 0xFFFF {
            NO_LINK => NONE,
            block => units.first_of(block),
        }
    }

    /// Goes to the next unit. The current one has to be loaded.
    fn step(&self, position: &mut Position) {
        *position = Position {
            at: self.after(position.at),
            byte: 0,
            units: position.units + 1,
        };
    }

    /// Moves on by `length` bytes, and copies those for which there is a place.
    pub(crate) fn walk(
        &mut self,
        position: &mut Position,
        mut length: usize,
        mut to: &mut [u8],
    ) -> Result<()> {
        while length > 0 {
            if position.units >= self.fs.log.units {
                return Err(Error::Damaged);
            }
            self.load(position.at, self.fs.log.generation)?;
            let n = length.min(self.room(position.at).saturating_sub(position.byte));
            if n == 0 {
                self.step(position);
                continue;
            }
            let from = self.fs.units.buf.get(position.byte..).unwrap_or(&[]);
            let (now, later) = to.split_at_mut(n.min(to.len()));
            copy(now, from);
            to = later;
            position.byte += n;
            length -= n;
        }
        Ok(())
    }

    fn walk_word(&mut self, position: &mut Position) -> Result<u32> {
        let mut bytes = [0; 4];
        self.walk(position, 4, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// The next record, whether it still counts or not.
    fn next_of_all(&mut self, cursor: &mut Cursor) -> Result<Option<Record>> {
        loop {
            let position = &mut cursor.position;
            if position.units >= self.fs.log.units {
                return Ok(None);
            }
            self.load(position.at, self.fs.log.generation)?;
            // Behind a change, the rest of its last unit is empty.
            let next = self.fs.units.buf.get(position.byte);
            if position.byte >= self.room(position.at) || next == Some(&0) {
                self.step(position);
                continue;
            }
            cursor.changes += usize::from(position.units >= self.fs.log.base);
            let mut words = [0; 3];
            for word in &mut words {
                *word = self.walk_word(position)?;
            }
            let record = Record {
                words,
                rest: *position,
            };
            self.walk(position, record.length(), &mut [])?;
            return Ok(Some(record));
        }
    }

    pub(crate) fn next(&mut self, cursor: &mut Cursor) -> Result<Option<Record>> {
        while let Some(record) = self.next_of_all(cursor)? {
            let log = &self.fs.log;
            let changed = log.changed.iter().take(log.changes);
            let mut later = changed.skip(cursor.changes);
            if record.kind() < REMOVED && !later.any(|&id| u32::from(id) == record.id()) {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// Finds a file or folder by its number.
    pub(crate) fn find_id(&mut self, id: u32) -> Result<Option<Record>> {
        let mut cursor = self.records();
        while let Some(record) = self.next(&mut cursor)? {
            if record.id() == id {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// Reads where the blocks of a file are. The position stops at its tail.
    pub(crate) fn extents(&mut self, record: &Record, to: &mut Position) -> Result<Extents> {
        let content = self.fs.units.content() as u32;
        let tail = (record.size() % content) as usize;
        let length = record.length().wrapping_sub(record.name() + tail);
        let mut extents = Extents::EMPTY;
        extents.count = length / 4;
        *to = record.rest;
        self.walk(to, record.name(), &mut [])?;
        let mut blocks = 0;
        for row in extents.rows.iter_mut().take(length / 4) {
            *row = self.walk_word(to)?;
            blocks += *row >> 16;
            if *row >> 16 == 0 {
                return Err(Error::Damaged);
            }
        }
        let units = record.size() / content;
        if length > MAX_EXTENTS * 4
            || length % 4 != 0
            || blocks != units.div_ceil(self.fs.units.per_block())
            || blocks > self.fs.units.blocks
            || record.id() == 0
            || !(1..=MAX_NAME).contains(&record.name())
        {
            return Err(Error::Damaged);
        }
        Ok(extents)
    }

    /// Sets a block in a map. One that is there already would belong to two.
    fn claim(&self, block: u32, map: &mut Map) -> Result<()> {
        if block >= self.fs.units.blocks || map.has(block) {
            return Err(Error::Damaged);
        }
        map.set(block, true);
        Ok(())
    }

    /// Sets the blocks of a file in the map.
    pub(crate) fn claim_file(&mut self, record: &Record, map: &mut Map) -> Result<()> {
        let extents = self.extents(record, &mut { record.rest })?;
        let mut result = Ok(());
        extents.each(|block| result = result.and_then(|()| self.claim(block, map)));
        result
    }

    /// The same for the blocks of the log.
    fn claim_log(&mut self, map: &mut Map) -> Result<()> {
        let mut at = self.fs.log.first;
        for _ in 0..self.fs.log_blocks() {
            self.claim(self.fs.units.block_of(at), map)?;
            at |= self.fs.units.per_block() - 1;
            // Behind the last block, there is nothing to read yet.
            if self.fs.log.end <= at
                && self.fs.units.block_of(self.fs.log.end) == self.fs.units.block_of(at)
            {
                break;
            }
            self.load(at, self.fs.log.generation)?;
            at = self.after(at);
        }
        Ok(())
    }

    // --- Starting ---

    /// Finds the newest log before `limit`, a generation and a unit, or returns 0. With
    /// `retire`, makes all others useless instead.
    pub(crate) fn scan(&mut self, limit: u64, retire: bool) -> Result<u64> {
        let mut best = 0;
        for block in 0..self.fs.units.blocks {
            let at = self.fs.units.first_of(block);
            self.raw(at)?;
            let units = &self.fs.units;
            let generation = word(&units.buf, 8);
            if word(&units.buf, 0) != MAGIC {
                continue;
            }
            if !units.is_good(at, generation) {
                self.fs.broken |= units.is_marked();
            } else if !retire {
                self.fs.others |= best != 0;
                let key = u64::from(generation) << 32 | u64::from(at);
                if key < limit {
                    best = best.max(key);
                }
            } else if at != self.fs.log.first {
                self.retire(at)?;
            }
        }
        Ok(best)
    }

    /// Reads the log that starts here, and with `repair` makes its last unit safe. Returns
    /// whether the log was finished.
    fn read_log(&mut self, first: u32, generation: u32, repair: bool) -> Result<bool> {
        self.fs.log = Log {
            first,
            generation,
            ..Log::EMPTY
        };
        let mut at = first;
        for units in 1..=self.fs.units.first_of(self.fs.units.blocks) {
            if at == NONE {
                break;
            }
            match self.load(at, generation) {
                Ok(()) => {}
                Err(Error::Damaged) if at < self.fs.units.first_of(self.fs.units.blocks) => {
                    if self.fs.units.is_marked() {
                        return Err(Error::Damaged);
                    }
                    if self.fs.units.marks && !self.fs.units.is_blank() {
                        self.fs.log.torn = at;
                    }
                    break;
                }
                Err(e) => return Err(e),
            }
            if repair && self.fs.units.marks && self.fs.units.mark_word() != 0 {
                self.rewrite(at)?;
                self.mark(at)?;
            }
            let ends = self.fs.units.buf[self.fs.units.content() - 1] != 0;
            at = self.after(at);
            if ends {
                let log = &mut self.fs.log;
                (log.end, log.units) = (at, units);
                if log.base == 0 {
                    log.base = units;
                }
            }
        }
        Ok(self.fs.log.units > 0)
    }

    /// Looks at each record, and finds the blocks in use.
    fn read_records(&mut self) -> Result<()> {
        let mut cursor = self.records();
        while let Some(record) = self.next_of_all(&mut cursor)? {
            if record.kind() > REMOVED && record.kind() < OPTIONAL {
                return Err(Error::Unsupported);
            }
            if cursor.changes > self.fs.log.changes {
                self.note(record.id())?;
            }
            self.fs.last_id = self.fs.last_id.max(record.id());
        }
        let mut used = Map::EMPTY;
        self.claim_log(&mut used)?;
        let mut cursor = self.records();
        while let Some(record) = self.next(&mut cursor)? {
            self.claim_file(&record, &mut used)?;
        }
        self.fs.used = used;
        self.fs.turn = self.fs.units.block_of(self.fs.log.first) + 1;
        Ok(())
    }

    /// Notes that a file changed.
    fn note(&mut self, id: u32) -> Result<()> {
        let log = &mut self.fs.log;
        let place = log.changed.get_mut(log.changes).ok_or(Error::Damaged)?;
        *place = id as u16;
        log.changes += 1;
        Ok(())
    }

    /// Starts from what is on the disk.
    pub(crate) fn start(&mut self, read_only: bool) -> Result<()> {
        self.reset()?;
        let mut limit = u64::MAX;
        // Only a cut leaves a log that is not finished, and the next start removes it.
        for _ in 0..4 {
            let key = self.scan(limit, false)?;
            if key == 0 {
                break;
            }
            limit = key;
            let (first, generation) = (key as u32, (key >> 32) as u32);
            self.fs.newest = self.fs.newest.max(generation);
            match self.load(first, generation) {
                // It was good a moment ago. So this is a log that was just being retired.
                Err(Error::Damaged) => continue,
                result => result?,
            }
            let head = &self.fs.units.buf;
            let (sizes, abilities) = (word(head, 4), word(head, 20));
            let ours = word(&self.head(0), 4);
            if sizes as u8 != VERSION || abilities as u16 != 0 {
                return Err(Error::Unsupported);
            }
            if abilities >> 16 & 0xFF != 0 {
                return Err(Error::Encrypted);
            }
            if abilities >> 24 != HEAD as u32 {
                return Err(Error::Unsupported);
            }
            if sizes != ours || word(head, 12) != self.fs.units.blocks {
                return Err(Error::OtherSize);
            }
            let read_only = read_only || word(head, 16) >> 16 != 0;
            if self.read_log(first, generation, !read_only)? {
                self.read_records()?;
                self.fs.read_only = read_only;
                return Ok(());
            }
            self.fs.broken = true;
        }
        Err(if self.is_new()? {
            Error::Blank
        } else if self.fs.broken {
            Error::Damaged
        } else {
            Error::Unknown
        })
    }

    /// After a cut, makes sure that the next start sees the same as this one. Without this, a
    /// change could come back after its blocks got other content.
    pub(crate) fn clean_up(&mut self) -> Result<()> {
        if self.fs.others {
            self.scan(0, true)?;
        }
        if self.fs.log.torn != NONE {
            self.retire(self.fs.log.torn)?;
        }
        Ok(())
    }

    /// Whether nothing was ever written here, except for a first `format` that was cut.
    fn is_new(&mut self) -> Result<bool> {
        for at in 0..self.fs.units.first_of(self.fs.units.blocks) {
            self.raw(at)?;
            // A cut leaves ones where zeros should be, but not the other way round.
            let is_cut = at == 0 && !word(&self.fs.units.buf, 0) & MAGIC == 0;
            if !is_cut && !self.fs.units.is_blank() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // --- Writing ---

    /// The start of a new log.
    fn head(&self, generation: u32) -> [u8; HEAD] {
        let units = &self.fs.units;
        let sizes = [
            VERSION,
            units.unit_bits() as u8,
            units.block_bits as u8,
            units.marks.into(),
        ];
        let mut head = [0; HEAD];
        copy(&mut head, &MAGIC.to_le_bytes());
        copy(&mut head[4..], &sizes);
        copy(&mut head[8..], &generation.to_le_bytes());
        copy(&mut head[12..], &units.blocks.to_le_bytes());
        head[23] = HEAD as u8;
        head
    }

    /// Takes a free block and erases it. `keep` more have to be free.
    pub(crate) fn allocate(&mut self, near: u32, keep: u32) -> Result<u32> {
        loop {
            let (mut free, mut run, mut longest, mut block) = (0, 0, 0, 0);
            for b in 0..self.fs.units.blocks {
                run += 1;
                if self.fs.used.has(b) {
                    run = 0;
                } else {
                    free += 1;
                }
                if run > longest {
                    (longest, block) = (run, b + 1 - run);
                }
            }
            if free <= keep {
                return Err(Error::Full);
            }
            // Next to the rest of the file, or the next one in turn, or where most room is.
            for b in [self.fs.turn, near] {
                if b < self.fs.units.blocks && !self.fs.used.has(b) {
                    block = b;
                }
            }
            self.fs.used.set(block, true);
            self.fs.turn = block + 1;
            match self.erase(block) {
                // Worn out. It stays in the map until the next start.
                Err(DiskError::NotKept) => {}
                result => return Ok(result.map(|()| block)?),
            }
        }
    }

    /// Writes the current unit.
    fn flush(&mut self, ends: bool) -> Result<()> {
        let (at, generation) = (self.fs.writer.at, self.fs.writer.generation);
        let content = self.fs.units.content();
        let mut next = at + 1;
        if self.fs.units.is_first(next) {
            let log = &self.fs.log;
            let moves = generation != log.generation;
            let blocks = (self.fs.writer.units + 1) >> self.fs.units.per_block_bits();
            let half = self.fs.units.per_block() / 2;
            // A log that got as long again as it was moves, instead of getting another block.
            let grows = moves || self.fs.writer.units < log.base + log.base.max(half);
            let keep = if moves && !ends { 0 } else { blocks + 1 };
            let mut result = Err(Error::Full);
            if grows || !ends {
                result = self.allocate(NONE, keep);
            }
            let link = match result {
                Ok(block) => block,
                // Then it moves before the next change.
                Err(Error::Full) if ends => NO_LINK,
                Err(e) => return Err(e),
            };
            next = if link == NO_LINK {
                NONE
            } else {
                self.fs.units.first_of(link)
            };
            copy(
                &mut self.fs.writer.unit[content - LINK..],
                &(link as u16).to_le_bytes(),
            );
        }
        self.fs.writer.unit[content - 1] = ends.into();
        self.store(at, generation)?;
        self.mark(at)?;
        self.begin(next, self.fs.writer.units + 1);
        Ok(())
    }

    fn begin(&mut self, at: u32, units: u32) {
        let w = &mut self.fs.writer;
        (w.at, w.units, w.length) = (at, units, 0);
        w.unit.fill(0);
    }

    fn push(&mut self, mut bytes: &[u8]) -> Result<()> {
        while !bytes.is_empty() {
            let room = self.room(self.fs.writer.at);
            let w = &mut self.fs.writer;
            let place = w.unit.get_mut(w.length..room).unwrap_or(&mut []);
            if place.is_empty() {
                self.flush(false)?;
                continue;
            }
            copy(place, bytes);
            let n = place.len().min(bytes.len());
            w.length += n;
            bytes = bytes.get(n..).unwrap_or(&[]);
        }
        Ok(())
    }

    fn push_words(&mut self, words: &[u32]) -> Result<()> {
        words.iter().try_for_each(|w| self.push(&w.to_le_bytes()))
    }

    fn push_file(&mut self, file: &File) -> Result<()> {
        let rows = file.extents.rows();
        let tail = file.tail();
        let name = file.name.len();
        let length = name + rows.len() * 4 + tail.len();
        let size = file.size(self.fs.units.content());
        self.push_words(&Record::new(
            file.kind,
            name,
            file.id,
            file.parent,
            length,
            size,
        ))?;
        self.push(file.name)?;
        self.push_words(rows)?;
        self.push(tail)
    }

    /// Makes a change valid, all of it or nothing: this file or folder is as given here now,
    /// and the one with the number `removed` is gone.
    pub(crate) fn commit(&mut self, file: Option<&File>, removed: u32) -> Result<()> {
        if self.fs.read_only {
            return Err(Error::ReadOnly);
        }
        // What the record speaks of has to be there before it.
        self.disk.sync()?;
        let mut dead = Map::EMPTY;
        for id in [removed, file.map_or(0, |f| f.id)] {
            if let Some(record) = self.find_id(id)? {
                self.claim_file(&record, &mut dead)?;
            }
        }
        if let Some(file) = file {
            file.extents.each(|block| dead.set(block, false));
        }
        let mut result = Err(Error::Full);
        if self.fs.settled {
            result = self.add_change(file, removed);
        }
        self.fs.settled = false;
        let old = self.fs.log.first;
        while let Err(Error::Full | Error::Disk(DiskError::NotKept)) = result {
            let before = self.fs.used;
            let mut dead_log = dead;
            self.claim_log(&mut dead_log)?;
            result = self.move_log(file, removed);
            if result.is_ok() {
                dead = dead_log;
                break;
            }
            self.fs.used = before;
            if result == Err(Error::Full) {
                break;
            }
            // Worn out. Another block has to do.
            let bad = self.fs.units.block_of(self.fs.writer.at);
            self.fs.used.set(bad, true);
        }
        result?;
        self.fs.used.remove(&dead);
        if old != self.fs.log.first && old != NONE {
            self.retire(old)?;
        }
        self.fs.settled = true;
        Ok(())
    }

    /// Adds a change to the end of the log.
    fn add_change(&mut self, file: Option<&File>, removed: u32) -> Result<()> {
        let log = &self.fs.log;
        if log.end == NONE || log.changes + 2 > MAX_CHANGES {
            return Err(Error::Full);
        }
        self.fs.writer.generation = log.generation;
        self.begin(log.end, log.units);
        if removed != 0 {
            self.push_words(&Record::new(REMOVED, 0, removed, 0, 0, 0))?;
        }
        if let Some(file) = file {
            self.push_file(file)?;
        }
        self.finish()?;
        if removed != 0 {
            self.note(removed)?;
        }
        if let Some(file) = file {
            self.note(file.id)?;
        }
        Ok(())
    }

    /// Writes the unit that makes everything before it valid.
    fn finish(&mut self) -> Result<()> {
        self.flush(true)?;
        self.disk.sync()?;
        let (w, log) = (&self.fs.writer, &mut self.fs.log);
        if w.generation != log.generation {
            *log = Log {
                generation: w.generation,
                base: w.units,
                ..Log::EMPTY
            };
        }
        (log.end, log.units) = (w.at, w.units);
        Ok(())
    }

    /// Writes a new log with everything that counts and this change.
    fn move_log(&mut self, file: Option<&File>, removed: u32) -> Result<()> {
        self.fs.newest += 1;
        self.fs.writer.generation = self.fs.newest;
        let first = self.allocate(NONE, 0)?;
        let first = self.fs.units.first_of(first);
        self.begin(first, 0);
        self.push(&self.head(self.fs.newest))?;
        let mut cursor = self.records();
        while let Some(record) = self.next(&mut cursor)? {
            if record.id() == removed || file.is_some_and(|f| f.id == record.id()) {
                continue;
            }
            self.push_words(&record.words)?;
            let mut rest = record.rest;
            for _ in 0..record.length() {
                let mut byte = [0];
                self.walk(&mut rest, 1, &mut byte)?;
                self.push(&byte)?;
            }
        }
        if let Some(file) = file {
            self.push_file(file)?;
            // Otherwise the volume could not even delete any more.
            let blocks = self.fs.units.block_of(self.fs.writer.units) + 1;
            if self.fs.free() + self.fs.log_blocks() < blocks {
                return Err(Error::Full);
            }
        }
        self.finish()?;
        self.fs.log.first = first;
        Ok(())
    }
}
