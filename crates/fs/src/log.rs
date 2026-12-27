//! The log. It holds all files and folders as records, and one checked unit at its end makes
//! each change valid. When it is long, what still counts moves to a new one.

use crate::unit::{Map, NO_BLOCK, Place, Unit, half, word};
use crate::{Disk, DiskError, Error, File, Fs, MAX_CHANGES, MAX_EXTENTS, MAX_NAME, Result};

const MAGIC: u32 = u32::from_le_bytes(*b"AUFS");
pub const VERSION: u8 = 1;
/// The part of a log's first unit that says what the volume is.
const HEAD: usize = 32;
const RECORD: usize = 12;
/// At the end of a log unit's content: the number of the next block, only in the last unit of a
/// block, and whether a change ends here.
const LINK: usize = 3;

/// What a record says. Zero is only padding.
pub const FILE: u8 = 1;
pub const FOLDER: u8 = 2;
const REMOVED: u8 = 3;
/// A reader may skip records from here on.
const OPTIONAL: u8 = 0x80;

/// The valid log.
pub struct Log {
    pub first: u32,
    pub generation: u32,
    /// Where the next unit goes, or `NO_BLOCK` if the log has to move first.
    end: Place,
    /// A unit that a cut left half written.
    torn: Place,
    /// How many units it has, and how many of them came with the last move.
    units: u32,
    base: u32,
    blocks: u32,
    /// The files that changed since the last move, the newest last.
    changed: [u16; MAX_CHANGES],
    changes: usize,
}

impl Log {
    pub const EMPTY: Self = Self {
        first: NO_BLOCK,
        generation: 0,
        end: Place {
            block: NO_BLOCK,
            unit: 0,
        },
        torn: Place {
            block: NO_BLOCK,
            unit: 0,
        },
        units: 0,
        base: 0,
        blocks: 0,
        changed: [0; MAX_CHANGES],
        changes: 0,
    };

    fn note(&mut self, id: u32) -> Result<()> {
        let place = self.changed.get_mut(self.changes).ok_or(Error::Damaged)?;
        *place = id as u16;
        self.changes += 1;
        Ok(())
    }
}

/// The unit of a log that is being filled.
pub struct Writer {
    at: Place,
    length: usize,
    generation: u32,
    units: u32,
    blocks: u32,
    pub unit: Unit,
}

impl Writer {
    pub const EMPTY: Self = Self {
        at: Log::EMPTY.end,
        length: 0,
        generation: 0,
        units: 0,
        blocks: 0,
        unit: [0; crate::unit::UNIT_MAX],
    };
}

/// A position in the log.
#[derive(Clone, Copy)]
pub struct Position {
    at: Place,
    byte: usize,
    /// How many units of the log are before it. This also ends every walk.
    units: u32,
}

/// Walks over the records.
pub struct Cursor {
    position: Position,
    /// How many records came since the last move of the log.
    changes: usize,
    /// Also the records that do not count any more.
    pub all: bool,
}

/// The start of a record. Behind it are the name, the extents and the tail.
#[derive(Clone, Copy)]
pub struct Record {
    pub kind: u8,
    pub name: usize,
    pub id: u32,
    pub parent: u32,
    length: usize,
    pub size: u32,
    pub rest: Position,
    bytes: [u8; RECORD],
}

impl Record {
    pub fn extents(&self, tail: usize) -> usize {
        self.length.saturating_sub(self.name + tail) / 4
    }
}

impl Fs {
    // --- Reading ---

    pub fn records(&self) -> Cursor {
        Cursor {
            position: Position {
                at: Place {
                    block: self.log.first,
                    unit: 0,
                },
                byte: HEAD,
                units: 0,
            },
            changes: 0,
            all: false,
        }
    }

    /// How many bytes of records this unit of a log can hold.
    fn room(&self, unit: u32) -> usize {
        let last = unit + 1 == self.units.per_block();
        self.units.content() - if last { LINK } else { 1 }
    }

    /// Goes to the next unit. The current one has to be loaded.
    fn step(&self, position: &mut Position) {
        position.byte = 0;
        position.units += 1;
        position.at = self.after(position.at);
    }

    fn after(&self, at: Place) -> Place {
        let unit = at.unit + 1;
        if unit < self.units.per_block() {
            return Place { unit, ..at };
        }
        Place {
            block: half(&self.units.buf, self.units.content() - LINK),
            unit: 0,
        }
    }

    /// Moves on by `length` bytes, and copies them if there is a place for them.
    pub fn walk(
        &mut self,
        disk: &mut dyn Disk,
        position: &mut Position,
        mut length: usize,
        mut to: Option<&mut [u8]>,
    ) -> Result<()> {
        while length > 0 {
            if position.units >= self.log.units {
                return Err(Error::Damaged);
            }
            self.units.load(disk, position.at, self.log.generation)?;
            let room = self.room(position.at.unit).saturating_sub(position.byte);
            if room == 0 {
                self.step(position);
                continue;
            }
            let n = room.min(length);
            if let Some(buf) = to {
                let (now, later) = buf.split_at_mut(n);
                now.copy_from_slice(&self.units.buf[position.byte..position.byte + n]);
                to = Some(later);
            }
            position.byte += n;
            length -= n;
        }
        Ok(())
    }

    pub fn next(&mut self, disk: &mut dyn Disk, cursor: &mut Cursor) -> Result<Option<Record>> {
        while cursor.position.units < self.log.units {
            let from = &mut cursor.position;
            self.units.load(disk, from.at, self.log.generation)?;
            // Behind a change, the rest of its last unit is empty.
            if from.byte >= self.room(from.at.unit) || self.units.buf[from.byte] == 0 {
                self.step(from);
                continue;
            }
            let is_change = from.units >= self.log.base;
            let mut bytes = [0; RECORD];
            self.walk(disk, from, RECORD, Some(&mut bytes))?;
            let record = Record {
                kind: bytes[0],
                name: bytes[1].into(),
                id: half(&bytes, 2),
                parent: half(&bytes, 4),
                length: half(&bytes, 6) as usize,
                size: word(&bytes, 8),
                rest: *from,
                bytes,
            };
            self.walk(disk, from, record.length, None)?;
            let later = if is_change {
                cursor.changes += 1;
                cursor.changes
            } else {
                0
            };
            let changed = &self.log.changed[..self.log.changes];
            let is_replaced = || {
                changed
                    .iter()
                    .skip(later)
                    .any(|&id| u32::from(id) == record.id)
            };
            if cursor.all || record.kind < REMOVED && !is_replaced() {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// Sets the blocks of a file in the map. A block that is there already belongs to two.
    pub fn collect(&mut self, disk: &mut dyn Disk, record: &Record, map: &mut Map) -> Result<()> {
        let mut position = record.rest;
        self.walk(disk, &mut position, record.name, None)?;
        let units = record.size / self.units.content() as u32;
        let tail = record.size as usize % self.units.content();
        let mut blocks = 0;
        for _ in 0..record.extents(tail) {
            let mut extent = [0; 4];
            self.walk(disk, &mut position, 4, Some(&mut extent))?;
            let (start, count) = (half(&extent, 0), half(&extent, 2));
            if count == 0 {
                return Err(Error::Damaged);
            }
            for block in start..start + count {
                if block >= self.units.blocks || map.has(block) {
                    return Err(Error::Damaged);
                }
                map.set(block, true);
            }
            blocks += count;
        }
        if blocks != units.div_ceil(self.units.per_block()) {
            return Err(Error::Damaged);
        }
        Ok(())
    }

    /// The same for the blocks of the log.
    fn collect_log(&mut self, disk: &mut dyn Disk, map: &mut Map) -> Result<()> {
        let mut block = self.log.first;
        for n in 1..=self.log.blocks {
            if block >= self.units.blocks || map.has(block) {
                return Err(Error::Damaged);
            }
            map.set(block, true);
            if n < self.log.blocks {
                let at = Place {
                    block,
                    unit: self.units.per_block() - 1,
                };
                self.units.load(disk, at, self.log.generation)?;
                block = self.after(at).block;
            }
        }
        Ok(())
    }

    // --- Starting ---

    /// Finds the newest log before `limit`, a generation and a block. Counts all of them.
    fn find_log(&mut self, disk: &mut dyn Disk, limit: u64) -> Result<(u64, u32)> {
        let mut best = 0;
        let mut found = 0;
        for block in 0..self.units.blocks {
            let at = Place { block, unit: 0 };
            self.units.raw(disk, at)?;
            let head = &self.units.buf;
            let generation = word(head, 8);
            if word(head, 0) != MAGIC {
                continue;
            }
            if self.units.is_good(at, generation) {
                let key = u64::from(generation) << 32 | u64::from(block);
                found += 1;
                if key < limit {
                    best = best.max(key);
                }
            } else if self.units.is_marked() {
                self.broken = true;
            }
        }
        Ok((best, found))
    }

    /// Reads the log that starts here, and with `repair` makes its last unit safe. Returns
    /// whether the log was finished.
    fn read_log(&mut self, disk: &mut dyn Disk, block: u32, repair: bool) -> Result<bool> {
        let mut at = Place { block, unit: 0 };
        let generation = self.generation;
        self.log = Log {
            first: block,
            generation,
            ..Log::EMPTY
        };
        let mut blocks = 1;
        for units in 1..=self.units.blocks << self.units.per_block_bits() {
            match self.units.load(disk, at, generation) {
                Ok(()) => {}
                Err(Error::Damaged) if at.block < self.units.blocks => {
                    if self.units.marks && self.units.is_marked() {
                        return Err(Error::Damaged);
                    }
                    if self.units.marks && !self.units.is_blank() {
                        self.log.torn = at;
                    }
                    break;
                }
                Err(e) => return Err(e),
            }
            if repair && self.units.marks && self.units.mark_word() != 0 {
                self.units.strengthen(disk, at)?;
            }
            let ends = self.units.buf[self.units.content() - 1] != 0;
            at = self.after(at);
            blocks += u32::from(at.unit == 0 && at.block != NO_BLOCK);
            if ends {
                self.log.end = at;
                self.log.units = units;
                self.log.blocks = blocks;
                if self.log.base == 0 {
                    self.log.base = units;
                }
            }
            if at.block == NO_BLOCK {
                break;
            }
        }
        Ok(self.log.units > 0)
    }

    /// Looks at each record, and finds the blocks in use.
    fn read_records(&mut self, disk: &mut dyn Disk) -> Result<()> {
        let mut cursor = self.records();
        cursor.all = true;
        while let Some(record) = self.next(disk, &mut cursor)? {
            if cursor.changes > self.log.changes {
                self.log.note(record.id)?;
            }
            self.last_id = self.last_id.max(record.id);
            let tail = record.size as usize % self.units.content();
            let extents = record.length.wrapping_sub(record.name + tail);
            if record.kind > REMOVED && record.kind < OPTIONAL {
                return Err(Error::Unsupported);
            }
            if record.kind < REMOVED
                && (extents > MAX_EXTENTS * 4
                    || extents % 4 != 0
                    || record.id == 0
                    || !(1..=MAX_NAME).contains(&record.name))
            {
                return Err(Error::Damaged);
            }
        }
        let mut used = Map::EMPTY;
        self.collect_log(disk, &mut used)?;
        let mut cursor = self.records();
        while let Some(record) = self.next(disk, &mut cursor)? {
            self.collect(disk, &record, &mut used)?;
        }
        self.used = used;
        self.turn = self.log.first + 1;
        Ok(())
    }

    /// Starts from what is on the disk.
    pub(crate) fn start(&mut self, disk: &mut dyn Disk, read_only: bool) -> Result<()> {
        self.reset(disk)?;
        let mut limit = u64::MAX;
        // Only a cut leaves a log that is not finished, and the next start removes it.
        for _ in 0..4 {
            let (key, found) = self.find_log(disk, limit)?;
            if key == 0 {
                break;
            }
            self.generation = (key >> 32) as u32;
            self.newest = self.newest.max(self.generation);
            let block = key as u32;
            let at = Place { block, unit: 0 };
            match self.units.load(disk, at, self.generation) {
                // It was good a moment ago. So this is a log that was just being retired.
                Err(Error::Damaged) => {
                    limit = key;
                    continue;
                }
                result => result?,
            }
            let head = &self.units.buf;
            if head[4] != VERSION || half(head, 20) != 0 || usize::from(head[23]) < HEAD {
                return Err(Error::Unsupported);
            }
            if head[22] != 0 {
                return Err(Error::Encrypted);
            }
            if u32::from(head[6]) != self.units.block_bits || word(head, 12) != self.units.blocks {
                return Err(Error::OtherSize);
            }
            let read_only = read_only || half(head, 18) != 0;
            if !self.read_log(disk, block, !read_only)? {
                limit = key;
                self.broken = true;
                continue;
            }
            self.read_records(disk)?;
            self.read_only = read_only;
            if !read_only && self.clean_up(disk, found > 1).is_err() {
                // A worn disk can still be read.
                self.read_only = true;
            }
            return Ok(());
        }
        Err(if self.is_new(disk)? {
            Error::Blank
        } else if self.broken {
            Error::Damaged
        } else {
            Error::Unknown
        })
    }

    /// After a cut, makes sure that the next start sees the same as this one. Without this, a
    /// change could come back after its blocks got other content.
    fn clean_up(&mut self, disk: &mut dyn Disk, others: bool) -> Result<()> {
        if others {
            self.retire_others(disk)?;
        }
        if self.log.torn.block != NO_BLOCK {
            self.units.retire(disk, self.log.torn)?;
        }
        Ok(())
    }

    pub fn retire_others(&mut self, disk: &mut dyn Disk) -> Result<()> {
        for block in 0..self.units.blocks {
            let at = Place { block, unit: 0 };
            self.units.raw(disk, at)?;
            let generation = word(&self.units.buf, 8);
            if block != self.log.first
                && word(&self.units.buf, 0) == MAGIC
                && self.units.is_good(at, generation)
            {
                self.units.retire(disk, at)?;
            }
        }
        disk.sync()?;
        Ok(())
    }

    /// Whether nothing was ever written here, except for a first `format` that was cut.
    fn is_new(&mut self, disk: &mut dyn Disk) -> Result<bool> {
        self.head(1);
        for block in 0..self.units.blocks {
            for unit in 0..self.units.per_block() {
                self.units.raw(disk, Place { block, unit })?;
                let is_first = block == 0 && unit == 0;
                let content = self.units.content();
                let mut pairs = self.units.buf[..content].iter().zip(&self.writer.unit);
                let is_cut = is_first && pairs.all(|(disk, head)| !disk & head == 0);
                if !is_cut && !self.units.is_blank() {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    // --- Writing ---

    /// Begins the first unit of a new log.
    fn head(&mut self, generation: u32) {
        let unit = &mut self.writer.unit;
        unit.fill(0);
        unit[..4].copy_from_slice(&MAGIC.to_le_bytes());
        unit[4] = VERSION;
        unit[5] = self.units.unit_bits() as u8;
        unit[6] = self.units.block_bits as u8;
        unit[7] = self.units.marks.into();
        unit[8..12].copy_from_slice(&generation.to_le_bytes());
        unit[12..16].copy_from_slice(&self.units.blocks.to_le_bytes());
        unit[23] = HEAD as u8;
        self.writer.length = HEAD;
    }

    /// Takes a free block and erases it. `keep` more have to be free.
    pub fn allocate(&mut self, disk: &mut dyn Disk, near: u32, keep: u32) -> Result<u32> {
        loop {
            let (mut free, mut run) = (0, 0);
            let (mut longest, mut block) = (0, 0);
            for b in 0..self.units.blocks {
                run += 1;
                if self.used.has(b) {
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
            for b in [self.turn, near] {
                if b < self.units.blocks && !self.used.has(b) {
                    block = b;
                }
            }
            self.used.set(block, true);
            self.turn = block + 1;
            match self.units.erase(disk, block) {
                // Worn out. It stays in the map until the next start.
                Err(DiskError::NotKept) => {}
                result => return Ok(result.map(|()| block)?),
            }
        }
    }

    pub fn free(&self) -> u32 {
        let blocks = 0..self.units.blocks;
        blocks.filter(|&b| !self.used.has(b)).count() as u32
    }

    /// The blocks that files cannot have, so that a full volume can still delete.
    pub fn kept_back(&self) -> u32 {
        self.log.blocks + 1
    }

    /// Whether the log may get one more block. Otherwise it moves when this one is full.
    fn may_grow(&self) -> bool {
        let (w, log) = (&self.writer, &self.log);
        let since = w.units.saturating_sub(log.base);
        w.generation != log.generation || since < log.base.max(self.units.per_block() / 2)
    }

    /// Writes the current unit.
    fn flush(&mut self, disk: &mut dyn Disk, ends: bool) -> Result<()> {
        let at = self.writer.at;
        let content = self.units.content();
        let mut next = Place {
            unit: at.unit + 1,
            ..at
        };
        if next.unit == self.units.per_block() {
            next = Log::EMPTY.end;
            let is_new = self.writer.generation != self.log.generation;
            let keep = if is_new && !ends {
                0
            } else {
                self.writer.blocks + 1
            };
            if !ends || self.may_grow() {
                match self.allocate(disk, NO_BLOCK, keep) {
                    Ok(block) => {
                        next.block = block;
                        self.writer.blocks += 1;
                    }
                    // Then it moves before the next change.
                    Err(Error::Full) if ends => {}
                    Err(e) => return Err(e),
                }
            }
            let link = (next.block as u16).to_le_bytes();
            self.writer.unit[content - LINK..content - 1].copy_from_slice(&link);
        }
        let w = &mut self.writer;
        w.unit[content - 1] = ends.into();
        self.units.store(disk, at, w.generation, &mut w.unit)?;
        self.units.mark(disk, at)?;
        w.unit.fill(0);
        w.length = 0;
        w.at = next;
        w.units += 1;
        Ok(())
    }

    fn push(&mut self, disk: &mut dyn Disk, mut bytes: &[u8]) -> Result<()> {
        while !bytes.is_empty() {
            let room = self.room(self.writer.at.unit) - self.writer.length;
            if room == 0 {
                self.flush(disk, false)?;
                continue;
            }
            let (now, later) = bytes.split_at(room.min(bytes.len()));
            let w = &mut self.writer;
            w.unit[w.length..w.length + now.len()].copy_from_slice(now);
            w.length += now.len();
            bytes = later;
        }
        Ok(())
    }

    fn push_file(&mut self, disk: &mut dyn Disk, file: &File) -> Result<()> {
        let extents = file.extents();
        let tail = file.tail();
        let length = file.name.len() + extents.len() * 4 + tail.len();
        let size = file.size(self.units.content());
        self.push(disk, &[file.kind, file.name.len() as u8])?;
        for half in [file.id, file.parent, length as u32, size, size >> 16] {
            self.push(disk, &(half as u16).to_le_bytes())?;
        }
        self.push(disk, file.name)?;
        for extent in extents {
            self.push(disk, &extent.start.to_le_bytes())?;
            self.push(disk, &extent.count.to_le_bytes())?;
        }
        self.push(disk, tail)
    }

    /// Makes a change valid, all of it or nothing: this file or folder is as given here now,
    /// and the one with the number `removed` is gone.
    pub fn commit(&mut self, disk: &mut dyn Disk, file: Option<&File>, removed: u32) -> Result<()> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        // What the record speaks of has to be there before it.
        disk.sync()?;
        let mut dead = Map::EMPTY;
        let mut cursor = self.records();
        while let Some(record) = self.next(disk, &mut cursor)? {
            if record.id == removed || file.is_some_and(|f| f.id == record.id) {
                self.collect(disk, &record, &mut dead)?;
            }
        }
        if let Some(file) = file {
            file.collect(&mut dead, false);
        }
        let mut result = Err(Error::Full);
        if self.settled {
            result = self.add_change(disk, file, removed);
        }
        self.settled = false;
        while let Err(Error::Full | Error::Disk(DiskError::NotKept)) = result {
            let before = self.used;
            let first = Place {
                block: self.log.first,
                unit: 0,
            };
            let mut old = dead;
            self.collect_log(disk, &mut old)?;
            result = self.move_log(disk, file, removed);
            if result.is_ok() {
                self.used.remove(&old);
                if first.block != NO_BLOCK {
                    self.units.retire(disk, first)?;
                    disk.sync()?;
                }
                break;
            }
            self.used = before;
            if let Err(Error::Full) = result {
                break;
            }
            // Worn out. Another block has to do.
            self.used.set(self.writer.at.block, true);
        }
        result?;
        self.used.remove(&dead);
        self.settled = true;
        Ok(())
    }

    /// Adds a change to the end of the log.
    fn add_change(&mut self, disk: &mut dyn Disk, file: Option<&File>, removed: u32) -> Result<()> {
        let log = &self.log;
        if log.end.block == NO_BLOCK || log.changes + 2 > MAX_CHANGES {
            return Err(Error::Full);
        }
        let w = &mut self.writer;
        (w.at, w.units, w.blocks) = (log.end, log.units, log.blocks);
        (w.generation, w.length) = (log.generation, 0);
        w.unit.fill(0);
        if removed != 0 {
            let id = removed as u16;
            self.push(disk, &[REMOVED, 0, id as u8, (id >> 8) as u8])?;
            self.push(disk, &[0; RECORD - 4])?;
        }
        if let Some(file) = file {
            self.push_file(disk, file)?;
        }
        self.flush(disk, true)?;
        disk.sync()?;
        if removed != 0 {
            self.log.note(removed)?;
        }
        if let Some(file) = file {
            self.log.note(file.id)?;
        }
        self.take_over();
        Ok(())
    }

    fn take_over(&mut self) {
        let (w, log) = (&self.writer, &mut self.log);
        (log.end, log.units, log.blocks) = (w.at, w.units, w.blocks);
    }

    /// Writes a new log with everything that counts and this change, and retires the old one.
    fn move_log(&mut self, disk: &mut dyn Disk, file: Option<&File>, removed: u32) -> Result<()> {
        self.newest += 1;
        self.head(self.newest);
        let block = self.allocate(disk, NO_BLOCK, 0)?;
        let w = &mut self.writer;
        w.at = Place { block, unit: 0 };
        (w.units, w.blocks, w.generation) = (0, 1, self.newest);
        let mut cursor = self.records();
        while let Some(record) = self.next(disk, &mut cursor)? {
            if record.id == removed || file.is_some_and(|f| f.id == record.id) {
                continue;
            }
            self.push(disk, &record.bytes)?;
            let mut rest = record.rest;
            let mut left = record.length;
            let mut part = [0; 32];
            while left > 0 {
                let n = left.min(part.len());
                self.walk(disk, &mut rest, n, Some(&mut part[..n]))?;
                self.push(disk, &part[..n])?;
                left -= n;
            }
        }
        if let Some(file) = file {
            self.push_file(disk, file)?;
            // Otherwise the volume could not even delete any more.
            if self.free() + self.log.blocks < self.writer.blocks {
                return Err(Error::Full);
            }
        }
        self.flush(disk, true)?;
        disk.sync()?;
        self.log = Log {
            first: block,
            generation: self.newest,
            base: self.writer.units,
            ..Log::EMPTY
        };
        self.take_over();
        Ok(())
    }
}
