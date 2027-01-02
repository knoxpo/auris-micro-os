//! The log. It holds all files and folders as records, and one checked unit at its end makes
//! each change valid. When it is long, what still counts moves to a new one.

use crate::unit::{DATA, EMPTY_UNIT, MAX_BLOCKS, Map, NONE, Unit, copy, word};
use crate::{Call, Error, File, Fs, MANY_FREE, MAX_CHANGES, MAX_EXTENTS, MAX_NAME, Result};

const MAGIC: u32 = u32::from_le_bytes(*b"AUFS");
const VERSION: u8 = 1;
/// The part of a log's first unit that says what the volume is.
const HEAD: usize = 32;
/// At the end of a log unit's content: the number of the next block, only in the last unit of a
/// block, and a byte with these bits.
const LINK: usize = 3;
/// A change ends here.
const ENDS: u8 = 1;
/// This is the first unit of a log. No content of a file can say so, because records do not
/// reach this place.
const FIRST: u8 = 2;
const NO_LINK: u32 = 0xFFFF;

/// What a record says. Zero is only padding.
pub const FILE: u32 = 1;
pub const FOLDER: u32 = 2;
const REMOVED: u32 = 3;
/// A reader may skip records from here on.
const OPTIONAL: u32 = 0x80;

/// The valid log.
#[repr(C)]
pub struct Log {
    first: u32,
    generation: u32,
    /// Where the next unit goes, or `NONE` if the log has to move first.
    end: u32,
    /// How many units it has, and how many of them came with the last move.
    units: u32,
    base: u32,
    /// A unit that a cut left half written.
    torn: u32,
    /// Its blocks, also one that has nothing in it yet.
    map: Map,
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
        map: Map::EMPTY,
        changed: [0; MAX_CHANGES],
        changes: 0,
    };

    pub fn clear(&mut self) {
        (self.first, self.generation, self.end) = (NONE, 0, NONE);
        (self.units, self.base, self.torn) = (0, 0, NONE);
        (self.changes, self.map) = (0, Map::EMPTY);
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.first == NONE
    }

    /// Notes that a file changed. 0 stands for a change that this version does not know.
    fn note(&mut self, id: u32) -> Result<()> {
        let place = self.changed.get_mut(self.changes).ok_or(Error::Damaged)?;
        *place = id as u16;
        self.changes += 1;
        Ok(())
    }
}

/// The unit of a log that is being filled.
#[repr(C)]
pub struct Writer {
    /// The first error. Nothing is written after it.
    result: Result<()>,
    at: u32,
    length: usize,
    generation: u32,
    units: u32,
    pub unit: Unit,
}

impl Writer {
    pub const EMPTY: Self = Self {
        result: Ok(()),
        at: NONE,
        length: 0,
        generation: 0,
        units: 0,
        unit: EMPTY_UNIT,
    };
}

/// A position in the log.
#[derive(Clone, Copy)]
struct Position {
    at: u32,
    byte: usize,
    /// How many units of the log are before it. This also ends every walk.
    units: u32,
}

/// Walks over the records that count.
pub struct Cursor {
    /// The current record, and where its name is.
    pub record: Record,
    name: Position,
    /// Where [`Call::walk`] goes on. After a step to the next record, this is at its name.
    position: Position,
    left: usize,
    /// How long the current record is, from its name on.
    length: usize,
    /// How many records came since the last move of the log.
    changes: usize,
}

impl Cursor {
    pub const EMPTY: Self = Self {
        record: Record([0; 3]),
        name: Position::EMPTY,
        position: Position::EMPTY,
        left: 0,
        length: 0,
        changes: 0,
    };
}

impl Position {
    const EMPTY: Self = Self {
        at: NONE,
        byte: 0,
        units: 0,
    };
}

/// The start of a record. Behind it are the name, the extents and the tail.
#[derive(Clone, Copy)]
pub struct Record([u32; 3]);

impl Record {
    pub fn kind(&self) -> u32 {
        self.0[0] & 0xFF
    }
    pub fn name(&self) -> usize {
        self.0[0] as usize >> 8 & 0xFF
    }
    pub fn id(&self) -> u32 {
        self.0[0] >> 16
    }
    pub fn parent(&self) -> u32 {
        self.0[1] & 0xFFFF
    }
    fn length(&self) -> usize {
        self.0[1] as usize >> 16
    }
    pub fn size(&self) -> u32 {
        self.0[2]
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
        let Some(row) = self.rows.get_mut(self.count) else {
            return false;
        };
        *row = block | 1 << 16;
        self.count += 1;
        true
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
    /// The blocks that files cannot have, so that a full volume can still delete.
    pub(crate) fn kept_back(&self) -> u32 {
        self.log.map.count() + 1
    }

    pub(crate) fn free(&self) -> u32 {
        // Blocks behind the end count as used.
        MAX_BLOCKS as u32 - self.used.count()
    }
}

impl Call<'_> {
    // --- Reading ---

    /// Goes before the first record.
    #[inline(never)] // Smaller.
    pub(crate) fn rewind(&mut self) {
        let cursor = &mut self.fs.cursor;
        (cursor.changes, cursor.length) = (0, 0);
        cursor.name = Position {
            at: self.fs.log.first,
            byte: HEAD,
            units: 0,
        };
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

    /// Brings the unit of the position into the buffer. How much of it is left is in
    /// `cursor.left` then. If that is nothing, it goes to the next unit. It does the same with
    /// `skip` where no record starts.
    fn here(&mut self, skip: bool) -> Result<()> {
        let Position { at, byte, units } = self.fs.cursor.position;
        if units >= self.fs.log.units {
            return Err(Error::Damaged);
        }
        self.load(at, self.fs.log.generation)?;
        let mut left = self.room(at).saturating_sub(byte);
        // Behind a change, the rest of its last unit is empty.
        if skip && self.fs.units.buf.get(byte) == Some(&0) {
            left = 0;
        }
        if left == 0 {
            self.fs.cursor.position = Position {
                at: self.after(at),
                byte: 0,
                units: units + 1,
            };
        }
        self.fs.cursor.left = left;
        Ok(())
    }

    /// Moves on by `length` bytes, and copies those for which there is a place.
    pub(crate) fn walk(&mut self, mut length: usize, mut to: &mut [u8]) -> Result<()> {
        while length > 0 {
            self.here(false)?;
            let n = self.fs.cursor.left.min(length);
            let position = &mut self.fs.cursor.position;
            let from = self.fs.units.buf.get(position.byte..).unwrap_or(&[]);
            let (now, later) = to.split_at_mut(n.min(to.len()));
            copy(now, from);
            to = later;
            position.byte += n;
            length -= n;
        }
        Ok(())
    }

    fn walk_word(&mut self) -> Result<u32> {
        let mut bytes = [0; 4];
        self.walk(4, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// Goes to the next record, whether it still counts or not.
    fn next_of_all(&mut self) -> Result<bool> {
        // Over the rest of the record before it.
        self.fs.cursor.position = self.fs.cursor.name;
        self.walk(self.fs.cursor.length, &mut [])?;
        self.fs.cursor.length = 0;
        loop {
            if self.fs.cursor.position.units >= self.fs.log.units {
                return Ok(false);
            }
            self.here(true)?;
            if self.fs.cursor.left > 0 {
                break;
            }
        }
        let is_change = self.fs.cursor.position.units >= self.fs.log.base;
        self.fs.cursor.changes += usize::from(is_change);
        for n in 0..3 {
            let word = self.walk_word()?;
            if let Some(to) = self.fs.cursor.record.0.get_mut(n) {
                *to = word;
            }
        }
        self.fs.cursor.name = self.fs.cursor.position;
        self.fs.cursor.length = self.fs.cursor.record.length();
        Ok(true)
    }

    /// Goes to the next record that counts.
    pub(crate) fn next(&mut self) -> Result<bool> {
        while self.next_of_all()? {
            let (log, cursor) = (&self.fs.log, &self.fs.cursor);
            let changed = log.changed.iter().take(log.changes);
            let mut later = changed.skip(cursor.changes);
            let id = cursor.record.id();
            if cursor.record.kind() < REMOVED && !later.any(|&i| u32::from(i) == id) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Finds a file or folder by its number.
    pub(crate) fn find_id(&mut self, id: u32) -> Result<bool> {
        self.rewind();
        while self.next()? {
            if self.fs.cursor.record.id() == id {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Reads where the blocks of the current file are. The position stops at its tail.
    pub(crate) fn extents(&mut self, extents: &mut Extents) -> Result<()> {
        let record = self.fs.cursor.record;
        let content = self.fs.units.content() as u32;
        let tail = (record.size() % content) as usize;
        let length = record.length().wrapping_sub(record.name() + tail);
        self.fs.cursor.position = self.fs.cursor.name;
        self.walk(record.name(), &mut [])?;
        let mut blocks = 0;
        extents.count = length / 4;
        for row in extents.rows.iter_mut().take(length / 4) {
            *row = self.walk_word()?;
            blocks += *row >> 16;
        }
        let units = record.size() / content;
        if length > MAX_EXTENTS * 4
            || !length.is_multiple_of(4)
            || extents.rows().iter().any(|row| row >> 16 == 0)
            || blocks != units.div_ceil(self.fs.units.per_block())
            || blocks > self.fs.units.blocks
            || !(1..=MAX_NAME).contains(&record.name())
        {
            return Err(Error::Damaged);
        }
        Ok(())
    }

    /// Sets a block in a map. One that is there already would belong to two.
    fn claim(&self, block: u32, map: &mut Map) -> Result<()> {
        if block >= self.fs.units.blocks || map.has(block) {
            return Err(Error::Damaged);
        }
        map.set(block, true);
        Ok(())
    }

    /// Sets the blocks of the current file in the map.
    pub(crate) fn claim_file(&mut self, map: &mut Map) -> Result<()> {
        let mut extents = Extents::EMPTY;
        self.extents(&mut extents)?;
        let mut result = Ok(());
        extents.each(|block| result = result.and_then(|()| self.claim(block, map)));
        result
    }

    /// The same for the file with this number, if the disk knows one.
    pub(crate) fn claim_id(&mut self, id: u32, map: &mut Map) -> Result<()> {
        if id != 0 && self.find_id(id)? {
            self.claim_file(map)?;
        }
        Ok(())
    }

    // --- Starting ---

    /// Finds the newest log with a number below `limit`. Its first unit is `NONE` if there is
    /// no such log.
    pub(crate) fn find_log(&mut self, limit: u32) -> Result<()> {
        self.fs.log.clear();
        for block in 0..self.fs.units.blocks {
            let at = self.fs.units.first_of(block);
            let generation = self.look_at(at)?;
            if generation > self.fs.log.generation && generation < limit {
                (self.fs.log.first, self.fs.log.generation) = (at, generation);
            }
        }
        self.fs.newest = self.fs.newest.max(self.fs.log.generation);
        Ok(())
    }

    /// The number of the log that starts in this unit, or 0. It is `NONE` if this can be the
    /// start of a log that a cut left half written: that may read as good at another time, and
    /// would have the number that the next log gets.
    fn look_at(&mut self, at: u32) -> Result<u32> {
        self.raw(at)?;
        let units = &self.fs.units;
        // A cut leaves ones where zeros should be, but not the other way round.
        let magic = word(&units.buf, 0);
        if !magic & MAGIC != 0 || units.is_blank() {
            return Ok(0);
        }
        let generation = word(&units.buf, 8);
        let is_first = units.buf[units.content() - 1] & FIRST != 0;
        // The numbers from `DATA` on stand for files.
        if magic == MAGIC && is_first && generation < DATA && units.is_good(at, generation) {
            return Ok(generation);
        }
        self.fs.broken |= units.is_marked();
        Ok(NONE)
    }

    /// Makes all other logs useless, also those that are only half written. What is in use is
    /// not looked at: a file can begin with anything.
    pub(crate) fn retire_others(&mut self) -> Result<()> {
        for block in 0..self.fs.units.blocks {
            let at = self.fs.units.first_of(block);
            if !self.fs.used.has(block) && self.look_at(at)? != 0 {
                self.retire(at)?;
            }
        }
        Ok(())
    }

    /// Reads the log that was found, and with `repair` makes its last unit safe. If that fails,
    /// the volume can only be read, without a last change that is not sure. Returns whether the
    /// log was finished.
    fn read_log(&mut self, repair: bool) -> Result<bool> {
        let generation = self.fs.log.generation;
        let mut map = Map::EMPTY;
        let (mut at, mut units) = (self.fs.log.first, 0);
        while at != NONE {
            if self.fs.units.is_first(at) {
                self.claim(self.fs.units.block_of(at), &mut map)?;
            }
            match self.load(at, generation) {
                Err(Error::Damaged) => {
                    if self.fs.units.is_marked() {
                        return Err(Error::Damaged);
                    }
                    if self.fs.units.marks && !self.fs.units.is_blank() {
                        self.fs.log.torn = at;
                    }
                    break;
                }
                result => result?,
            }
            if repair && self.fs.units.marks && self.fs.units.mark_word() != 0 {
                let is_marked = self.fs.units.is_marked();
                if self.rewrite(at).and_then(|()| self.mark(at)).is_err() {
                    self.fs.read_only = true;
                    // It may read differently later, and nobody was told that it is there.
                    if !is_marked {
                        break;
                    }
                }
            }
            let ends = self.fs.units.buf[self.fs.units.content() - 1] & ENDS != 0;
            at = self.after(at);
            units += 1;
            if ends {
                let log = &mut self.fs.log;
                (log.end, log.units) = (at, units);
                if log.base == 0 {
                    log.base = units;
                }
            }
        }
        self.fs.log.map = map;
        Ok(self.fs.log.units > 0)
    }

    /// Looks at each record, and finds the blocks in use.
    fn read_records(&mut self) -> Result<()> {
        self.rewind();
        while self.next_of_all()? {
            let record = self.fs.cursor.record;
            let mut id = record.id();
            if record.kind() > REMOVED {
                if record.kind() < OPTIONAL {
                    return Err(Error::Unsupported);
                }
                // It counts as a change, but of nothing that this version knows.
                id = 0;
            } else if id == 0 {
                return Err(Error::Damaged);
            }
            if self.fs.cursor.changes > self.fs.log.changes {
                self.fs.log.note(id)?;
            }
            self.fs.last_id = self.fs.last_id.max(id);
        }
        let mut used = self.fs.used;
        used.add_new(&self.fs.log.map, &Map::EMPTY);
        self.rewind();
        while self.next()? {
            self.claim_file(&mut used)?;
        }
        self.fs.used = used;
        self.fs.turn = self.fs.units.block_of(self.fs.log.first) + 1;
        Ok(())
    }

    /// Starts from what is on the disk. After an error, the volume has no files and no room.
    pub(crate) fn start(&mut self, read_only: bool) -> Result<()> {
        let result = self.reset().and_then(|()| self.read_disk(read_only));
        if result.is_err() {
            self.fs.log.clear();
            self.fs.used = Map::FULL;
            self.fs.read_only = true;
        }
        result
    }

    fn read_disk(&mut self, read_only: bool) -> Result<()> {
        let mut limit = NONE;
        // A cut leaves a log that is not finished. The next good start removes it.
        loop {
            self.find_log(limit)?;
            if self.fs.log.first == NONE {
                break;
            }
            limit = self.fs.log.generation;
            match self.load(self.fs.log.first, limit) {
                // It was good a moment ago. So this is a log that was just being retired.
                Err(Error::Damaged) => continue,
                result => result?,
            }
            let head = &self.fs.units.buf;
            let (sizes, abilities) = (word(head, 4), word(head, 20));
            let ours = self.head(0);
            if sizes as u8 != VERSION || abilities as u16 != 0 {
                return Err(Error::Unsupported);
            }
            if abilities != ours[5] {
                let has_cipher = abilities >> 16 & 0xFF != 0;
                return Err(if has_cipher {
                    Error::Encrypted
                } else {
                    Error::Unsupported
                });
            }
            if sizes != ours[1] || word(head, 12) != ours[3] {
                return Err(Error::OtherSize);
            }
            let read_only = read_only || word(head, 16) >> 16 != 0;
            self.fs.read_only = read_only;
            if self.read_log(!read_only)? {
                return self.read_records();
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
        self.retire_others()?;
        if self.fs.log.torn != NONE {
            self.retire(self.fs.log.torn)?;
        }
        Ok(())
    }

    /// Whether nothing was ever written here, except for a first `format` that was cut. That leaves ones where
    /// zeros should be, and not the other way round. Between its head and its end, the unit has only zeros, so there
    /// other data looks the same as a cut.
    fn is_new(&mut self) -> Result<bool> {
        for at in 0..self.fs.units.first_of(self.fs.units.blocks) {
            self.raw(at)?;
            let (buf, mut ours) = (&self.fs.units.buf, self.head(0).into_iter().enumerate());
            let is_cut = at == 0 && ours.all(|(n, ours)| !word(buf, n * 4) & ours == 0);
            if !is_cut && !self.fs.units.is_blank() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // --- Writing ---

    /// The start of a new log.
    fn head(&self, generation: u32) -> [u32; HEAD / 4] {
        let units = &self.fs.units;
        let sizes = VERSION as u32
            | units.unit_bits() << 8
            | units.block_bits() << 16
            | u32::from(units.marks) << 24;
        [
            MAGIC,
            sizes,
            generation,
            units.blocks,
            0,
            (HEAD as u32) << 24,
            0,
            0,
        ]
    }

    /// Takes a free block and erases it. `keep` more have to be free, and work. Its first unit is
    /// in `fs.new` then.
    pub(crate) fn allocate(&mut self, near: u32, keep: u32) -> Result<()> {
        loop {
            if self.fs.free() <= keep {
                return Err(Error::Full);
            }
            // Next to the rest of the file, or the next one in turn.
            let mut block = near;
            while self.fs.used.has(block) {
                block = self.fs.turn % MAX_BLOCKS as u32;
                self.fs.turn = block + 1;
            }
            match self.take(block) {
                // Worn out. It stays in the map until the next start.
                Err(Error::DiskNotKept) => {}
                Ok(()) => {
                    let new = self.fs.new;
                    let result = self.prove(keep);
                    self.fs.new = new;
                    if result.is_err() {
                        self.fs.used.set(block, false);
                    }
                    return result;
                }
                result => return result,
            }
        }
    }

    /// Makes sure that this many free blocks work. Otherwise the last good ones could go to files,
    /// and with only bad ones left for the log, nothing could be deleted any more. When many are
    /// free, some of them do work.
    fn prove(&mut self, keep: u32) -> Result<()> {
        for _ in 0..MAX_BLOCKS {
            let mut good = self.fs.proven;
            good.remove(&self.fs.used);
            if good.count() >= keep || self.fs.free() >= keep + MANY_FREE {
                return Ok(());
            }
            let block = self.fs.turn % MAX_BLOCKS as u32;
            self.fs.turn = block + 1;
            if self.fs.used.has(block) || self.fs.proven.has(block) {
                continue;
            }
            match self.take(block).and_then(|()| self.clear(block)) {
                // It stays in the map until the next start.
                Err(Error::DiskNotKept) => {}
                result => {
                    self.fs.used.set(block, false);
                    result?;
                    self.fs.proven.set(block, true);
                }
            }
        }
        Err(Error::Full)
    }

    /// Takes this block and erases it.
    pub(crate) fn take(&mut self, block: u32) -> Result<()> {
        self.fs.used.set(block, true);
        self.fs.turn = block + 1;
        self.fs.new = self.fs.units.first_of(block);
        self.erase(self.fs.new)
    }

    /// Writes the current unit.
    fn flush(&mut self, ends: bool) -> Result<()> {
        let (at, generation) = (self.fs.writer.at, self.fs.writer.generation);
        let content = self.fs.units.content();
        let mut next = at + 1;
        if self.fs.units.is_first(next) {
            let log = &self.fs.log;
            let moves = generation != log.generation;
            let blocks = (self.fs.writer.units + 1) >> self.fs.units.per_block_bits;
            let half = self.fs.units.per_block() / 2;
            // A log that got as long again as it was moves, instead of getting another block.
            let grows = moves || self.fs.writer.units < log.base + log.base.max(half);
            let keep = if moves && !ends { 0 } else { blocks + 1 };
            let mut result = Err(Error::Full);
            if grows || !ends {
                result = self.allocate(NONE, keep);
            }
            let link = match result {
                // Then it moves before the next change.
                Err(Error::Full) if ends => {
                    next = NONE;
                    NO_LINK
                }
                Err(e) => return Err(e),
                Ok(()) => {
                    next = self.fs.new;
                    self.fs.units.block_of(next)
                }
            };
            copy(
                &mut self.fs.writer.unit[content - LINK..],
                &link.to_le_bytes(),
            );
        }
        let first = if self.fs.writer.units == 0 { FIRST } else { 0 };
        self.fs.writer.unit[content - 1] = first | if ends { ENDS } else { 0 };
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

    /// Adds bytes to the log. Errors are kept in `writer.result`.
    fn push(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() && self.fs.writer.result.is_ok() {
            let room = self.room(self.fs.writer.at);
            let w = &mut self.fs.writer;
            let place = w.unit.get_mut(w.length..room).unwrap_or(&mut []);
            if place.is_empty() {
                let result = self.flush(false);
                self.fs.writer.result = result;
                continue;
            }
            copy(place, bytes);
            let n = place.len().min(bytes.len());
            w.length += n;
            bytes = bytes.get(n..).unwrap_or(&[]);
        }
    }

    fn push_words(&mut self, words: &[u32]) {
        words.iter().for_each(|w| self.push(&w.to_le_bytes()));
    }

    fn push_file(&mut self, file: &File) {
        let rows = file.extents.rows();
        let tail = file.tail();
        let length = file.name.len() + rows.len() * 4 + tail.len();
        self.push_words(&[
            file.kind | (file.name.len() as u32) << 8 | file.id << 16,
            file.parent | (length as u32) << 16,
            file.size(self.fs.units.content()),
        ]);
        self.push(file.name);
        self.push_words(rows);
        self.push(tail);
    }

    /// Makes a change valid, all of it or nothing: this file or folder is as given here now,
    /// and the one with the number `removed` is gone.
    pub(crate) fn commit(&mut self, file: Option<&File>, removed: u32) -> Result<()> {
        if self.fs.read_only {
            return Err(Error::ReadOnly);
        }
        // What the record speaks of has to be there before it.
        self.sync_disk()?;
        let mut dead = Map::EMPTY;
        self.claim_id(removed, &mut dead)?;
        self.claim_id(file.map_or(0, |f| f.id), &mut dead)?;
        if let Some(file) = file {
            file.extents.each(|block| dead.set(block, false));
        }
        let mut before = self.fs.used;
        let mut result = Err(Error::Full);
        if self.fs.settled {
            result = self.write_log(false, file, removed);
        }
        self.fs.settled = false;
        // Also after an error, the end of the log may point to a new block.
        self.fs.log.map.add_new(&self.fs.used, &before);
        while let Err(Error::Full | Error::DiskNotKept) = result {
            let old = self.fs.log.first;
            before = self.fs.used;
            result = self.write_log(true, file, removed);
            if result.is_ok() {
                dead.add_new(&self.fs.log.map, &Map::EMPTY);
                self.fs.log.map = Map::EMPTY;
                self.fs.log.map.add_new(&self.fs.used, &before);
                if old != NONE {
                    self.retire(old)?;
                }
                break;
            }
            if !matches!(result, Err(Error::Full | Error::DiskNotKept)) {
                // The disk failed. The new log may even be valid, so its blocks stay as they are
                // until the next start.
                break;
            }
            // What was written of the new log points to blocks that others will use.
            self.fs.used = before;
            self.retire_others()?;
            if result == Err(Error::Full) {
                break;
            }
            // Worn out. Another block has to do.
            let bad = self.fs.units.block_of(self.fs.writer.at);
            self.fs.used.set(bad, true);
        }
        result?;
        self.fs.used.remove(&dead);
        self.fs.settled = true;
        Ok(())
    }

    /// Adds a change to the end of the log. Or, if it moves, writes a new one with everything
    /// that counts and the change.
    fn write_log(&mut self, moves: bool, file: Option<&File>, removed: u32) -> Result<()> {
        let log = &self.fs.log;
        let (mut at, mut units) = (log.end, log.units);
        self.fs.writer.generation = log.generation;
        if moves {
            // No device gets there by itself. A new format starts again from 1.
            if self.fs.newest >= DATA - 1 {
                return Err(Error::Full);
            }
            self.fs.newest += 1;
            self.fs.writer.generation = self.fs.newest;
            self.allocate(NONE, 0)?;
            (at, units) = (self.fs.new, 0);
        } else if at == NONE || log.changes + 2 > MAX_CHANGES {
            return Err(Error::Full);
        }
        self.fs.writer.result = Ok(());
        self.begin(at, units);
        if moves {
            self.push_words(&self.head(self.fs.newest));
            self.rewind();
            while self.next()? {
                let record = self.fs.cursor.record;
                if record.id() == removed || file.is_some_and(|f| f.id == record.id()) {
                    continue;
                }
                self.push_words(&record.0);
                for _ in 0..record.length() {
                    let mut byte = [0];
                    self.walk(1, &mut byte)?;
                    self.push(&byte);
                }
            }
        } else if removed != 0 {
            self.push_words(&[REMOVED | removed << 16, 0, 0]);
        }
        if let Some(file) = file {
            self.push_file(file);
            // Otherwise the volume could not even delete any more.
            let blocks = self.fs.units.block_of(self.fs.writer.units) + 1;
            if moves {
                // Those of the old log work as well, without one that has nothing in it yet.
                let old = self.fs.log.units.div_ceil(self.fs.units.per_block());
                self.prove(blocks.saturating_sub(old))?;
            }
        }
        self.fs.writer.result?;
        // This unit makes everything before it valid.
        self.flush(true)?;
        self.sync_disk()?;
        let (w, log) = (&self.fs.writer, &mut self.fs.log);
        (log.end, log.units) = (w.at, w.units);
        if moves {
            (log.first, log.generation, log.base) = (at, w.generation, w.units);
            log.changes = 0;
            return Ok(());
        }
        for id in [removed, file.map_or(0, |f| f.id)] {
            if id != 0 {
                log.note(id)?;
            }
        }
        Ok(())
    }
}
