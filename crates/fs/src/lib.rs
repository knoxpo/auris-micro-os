//! Files and folders on any [`Disk`], such as RAM, flash or a card.
//!
//! ```
//! use auris_fs::{Fs, Open, RamDisk};
//!
//! let mut memory = [0; 8192];
//! let disk = &mut RamDisk::new(&mut memory);
//! let mut fs = Fs::new();
//! fs.format(disk)?;
//!
//! fs.create_dir(disk, "docs")?;
//! fs.put(disk, "docs/a.txt", b"hello")?;
//! let mut file = fs.open(disk, "docs/a.txt", Open::Append)?;
//! fs.write(disk, &mut file, b" again")?;
//! fs.close(disk, file)?;
//!
//! let mut buf = [0; 20];
//! let length = fs.get(disk, "docs/a.txt", &mut buf)?;
//! assert_eq!(&buf[..length], b"hello again");
//! # Ok::<(), auris_fs::Error>(())
//! ```
//!
//! Each change is there completely or not at all when the power goes: a file has what it had at
//! its last [`Fs::sync`] or [`Fs::close`]. The format is described in `docs/storage-format.md`.
//!
//! Every call gets the disk from outside. Always give the same disk to the same [`Fs`], and let
//! only one thread at a time use it.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod disk;
mod log;
mod unit;

pub use disk::{Disk, DiskError, DiskInfo, RamDisk};
pub use unit::MAX_BLOCKS;

use log::{FILE, FOLDER, Log, Record, Writer};
use unit::{Map, NO_BLOCK, Place, UNIT_MAX, Unit, Units, half};

/// The longest name of a file or folder, in bytes.
pub const MAX_NAME: usize = 64;
/// How many files can be open at the same time.
pub const MAX_OPEN: usize = 4;
/// In how many pieces a file can lie on the disk.
const MAX_EXTENTS: usize = 32;
/// How many records a log gets before it moves.
const MAX_CHANGES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no file or folder with this name.
    NotFound,
    /// Something with this name is there already.
    Exists,
    /// A folder where a file is needed, or a file where a folder is needed.
    WrongKind,
    /// The folder still has something in it.
    NotEmpty,
    /// The name is empty, too long, `.` or `..`, or a folder would be inside itself.
    BadName,
    /// The file is open, or a file of this folder.
    Busy,
    /// [`MAX_OPEN`] files are open.
    TooManyOpen,
    /// The file was opened for something else, an earlier call on it failed, or its volume was
    /// mounted again.
    NotOpen,
    /// The position is behind the end of the file.
    Outside,
    /// The file does not fit the buffer.
    BufferTooSmall,
    /// No room. With files in very many pieces, this can come before [`Fs::space`] is 0.
    Full,
    ReadOnly,
    /// The volume was whole once, and is not any more. Or a part of this file is not.
    Damaged,
    /// Nothing was ever written here.
    Blank,
    /// This is not a volume of Auris.
    Unknown,
    /// A volume, but made for a disk of another size.
    OtherSize,
    /// Made by a newer Auris, or the disk needs larger units.
    Unsupported,
    /// The volume is encrypted.
    Encrypted,
    /// The disk has less than eight blocks.
    TooSmall,
    /// The disk has more than [`MAX_BLOCKS`] blocks.
    TooLarge,
    Disk(DiskError),
}

pub type Result<T, E = Error> = core::result::Result<T, E>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Read,
    /// Writes to the end of the file, and creates it if it is not there.
    Append,
    /// Gives the file new content. The old one stays until the first [`Fs::sync`].
    Replace,
}

/// A row of blocks.
#[derive(Clone, Copy)]
struct Extent {
    start: u16,
    count: u16,
}

/// An open file. End it with [`Fs::close`] or [`Fs::discard`]. Otherwise it counts as open
/// until the volume is mounted again.
#[must_use = "a file stays open until `close` or `discard`"]
pub struct File<'a> {
    name: &'a [u8],
    kind: u8,
    id: u32,
    parent: u32,
    /// Its place in the list of open files, and which mount that belongs to.
    slot: usize,
    mount: u32,
    writes: bool,
    /// There is something that the disk does not know yet.
    changed: bool,
    /// The last block can take more, because everything in it was written since the start.
    fresh: bool,
    /// For reading.
    position: u32,
    /// How many whole units are on the disk.
    units: u32,
    pieces: usize,
    extents: [Extent; MAX_EXTENTS],
    /// What comes behind the whole units.
    fill: usize,
    unit: Unit,
}

impl File<'_> {
    fn extents(&self) -> &[Extent] {
        &self.extents[..self.pieces]
    }

    fn tail(&self) -> &[u8] {
        &self.unit[..self.fill]
    }

    fn size(&self, content: usize) -> u32 {
        self.units * content as u32 + self.fill as u32
    }

    fn collect(&self, map: &mut Map, on: bool) {
        for extent in self.extents() {
            for n in 0..extent.count {
                map.set(u32::from(extent.start) + u32::from(n), on);
            }
        }
    }

    /// The block with this number, counted inside the file.
    fn block(&self, mut n: u32) -> Option<u32> {
        for extent in self.extents() {
            let count = u32::from(extent.count);
            if n < count {
                return Some(u32::from(extent.start) + n);
            }
            n -= count;
        }
        None
    }
}

/// An open file, or what is still known about one that was closed.
#[derive(Clone, Copy)]
struct Slot {
    id: u32,
    parent: u32,
    is_open: bool,
    writes: bool,
    /// The last block of the file, if it can take more.
    block: u32,
}

impl Slot {
    const EMPTY: Self = Self {
        id: 0,
        parent: 0,
        is_open: false,
        writes: false,
        block: NO_BLOCK,
    };
}

/// What [`Fs::list`] finds.
#[derive(Clone, Copy)]
pub struct Entry {
    name: [u8; MAX_NAME],
    length: usize,
    pub is_folder: bool,
    pub size: u32,
}

impl Entry {
    /// The name. Every name that was written with this package is valid UTF-8.
    pub fn name(&self) -> Option<&str> {
        core::str::from_utf8(self.name_bytes()).ok()
    }

    pub fn name_bytes(&self) -> &[u8] {
        &self.name[..self.length]
    }
}

/// Where a list is. Files can be removed and created while it is used.
pub struct List {
    folder: u32,
    last: u32,
}

/// The state of a volume. It holds no disk.
pub struct Fs {
    units: Units,
    log: Log,
    writer: Writer,
    used: Map,
    /// The block after the one that was taken last, so that all get their turn.
    turn: u32,
    /// The highest number of a log that was ever seen here.
    newest: u32,
    generation: u32,
    last_id: u32,
    mounts: u32,
    read_only: bool,
    /// Whether the log on the disk is known to end where the state says. If not, it moves
    /// before anything else is written.
    settled: bool,
    broken: bool,
    slots: [Slot; MAX_OPEN],
}

impl Default for Fs {
    fn default() -> Self {
        Self::new()
    }
}

impl Fs {
    /// A state for [`mount`](Self::mount) or [`format`](Self::format). It fits in a `static`.
    pub const fn new() -> Self {
        Self {
            units: Units::new(),
            log: Log::EMPTY,
            writer: Writer::EMPTY,
            used: Map::EMPTY,
            turn: 0,
            newest: 0,
            generation: 0,
            last_id: 0,
            mounts: 0,
            read_only: true,
            settled: false,
            broken: false,
            slots: [Slot::EMPTY; MAX_OPEN],
        }
    }

    fn reset(&mut self, disk: &mut dyn Disk) -> Result<()> {
        self.log = Log::EMPTY;
        self.used = Map::EMPTY;
        self.turn = 0;
        (self.newest, self.last_id) = (0, 0);
        self.mounts = self.mounts.wrapping_add(1);
        (self.read_only, self.settled, self.broken) = (true, false, false);
        self.slots = [Slot::EMPTY; MAX_OPEN];
        self.units.start(&disk.info()?)
    }

    /// Makes an empty volume. Everything on the disk is lost, but not wiped.
    pub fn format(&mut self, disk: &mut dyn Disk) -> Result<()> {
        // A log that is there must not win against the new one.
        match self.start(disk, true) {
            Err(Error::Disk(e)) => return Err(e.into()),
            Err(e @ (Error::TooSmall | Error::TooLarge)) => return Err(e),
            _ => {}
        }
        let newest = self.newest;
        self.reset(disk)?;
        (self.newest, self.read_only) = (newest, false);
        self.commit(disk, None, 0)?;
        self.retire_others(disk)
    }

    /// Starts to use the volume on this disk, and finishes what a power cut interrupted. It
    /// never formats, and writes nothing if the last run ended well.
    pub fn mount(&mut self, disk: &mut dyn Disk) -> Result<()> {
        self.start(disk, false)
            .inspect_err(|_| self.log = Log::EMPTY)
    }

    /// The same, but never writes anything.
    pub fn mount_read_only(&mut self, disk: &mut dyn Disk) -> Result<()> {
        self.start(disk, true)
            .inspect_err(|_| self.log = Log::EMPTY)
    }

    // --- Names ---

    /// Finds an entry in a folder by its name.
    fn find(&mut self, disk: &mut dyn Disk, parent: u32, name: &[u8]) -> Result<Option<Record>> {
        let mut cursor = self.records();
        while let Some(record) = self.next(disk, &mut cursor)? {
            if record.parent == parent && record.name == name.len() {
                let mut buf = [0; MAX_NAME];
                let buf = &mut buf[..name.len()];
                self.walk(disk, &mut { record.rest }, name.len(), Some(buf))?;
                if buf == name {
                    return Ok(Some(record));
                }
            }
        }
        Ok(None)
    }

    /// Splits a path into the number of its folder and the last name. The way must not lead
    /// through the folder `avoid`.
    fn resolve<'a>(
        &mut self,
        disk: &mut dyn Disk,
        path: &'a str,
        avoid: u32,
    ) -> Result<(u32, &'a [u8])> {
        let mut parent = 0;
        let mut names = path.as_bytes().split(|&b| b == b'/');
        let mut name = names.next().unwrap_or(&[]);
        loop {
            if !(1..=MAX_NAME).contains(&name.len()) || name == b"." || name == b".." {
                return Err(Error::BadName);
            }
            let Some(next) = names.next() else {
                return Ok((parent, name));
            };
            let folder = self.find(disk, parent, name)?.ok_or(Error::NotFound)?;
            if folder.kind != FOLDER {
                return Err(Error::WrongKind);
            }
            if folder.id == avoid {
                return Err(Error::BadName);
            }
            parent = folder.id;
            name = next;
        }
    }

    fn look_up(&mut self, disk: &mut dyn Disk, path: &str) -> Result<Record> {
        let (parent, name) = self.resolve(disk, path, 0)?;
        self.find(disk, parent, name)?.ok_or(Error::NotFound)
    }

    /// Whether this file is open, or for a folder one that is directly in it.
    fn check_closed(&self, id: u32) -> Result<()> {
        let mut open = self.slots.iter().filter(|s| s.is_open);
        if open.any(|s| s.id == id || s.parent == id) {
            return Err(Error::Busy);
        }
        Ok(())
    }

    /// A number that no file has.
    fn new_id(&mut self, disk: &mut dyn Disk) -> Result<u32> {
        // There are far more numbers than a log can hold files.
        'next: loop {
            self.last_id = self.last_id % 0xFFFF + 1;
            let id = self.last_id;
            if self.slots.iter().any(|s| s.id == id) {
                continue;
            }
            let mut cursor = self.records();
            while let Some(record) = self.next(disk, &mut cursor)? {
                if record.id == id {
                    continue 'next;
                }
            }
            return Ok(id);
        }
    }

    // --- Open files ---

    fn new_file<'a>(kind: u8, parent: u32, name: &'a [u8]) -> File<'a> {
        File {
            name,
            kind,
            id: 0,
            parent,
            slot: MAX_OPEN,
            mount: 0,
            writes: true,
            changed: true,
            fresh: false,
            position: 0,
            units: 0,
            pieces: 0,
            extents: [Extent { start: 0, count: 0 }; MAX_EXTENTS],
            fill: 0,
            unit: [0; UNIT_MAX],
        }
    }

    /// Takes over what the disk knows about a file or folder.
    fn load(&mut self, disk: &mut dyn Disk, record: &Record, file: &mut File) -> Result<()> {
        let content = self.units.content();
        (file.id, file.kind) = (record.id, record.kind);
        file.units = record.size / content as u32;
        file.fill = record.size as usize % content;
        let mut position = record.rest;
        self.walk(disk, &mut position, record.name, None)?;
        file.pieces = record.extents(file.fill).min(MAX_EXTENTS);
        for extent in &mut file.extents[..file.pieces] {
            let mut b = [0; 4];
            self.walk(disk, &mut position, 4, Some(&mut b))?;
            extent.start = half(&b, 0) as u16;
            extent.count = half(&b, 2) as u16;
        }
        let tail = &mut file.unit[..file.fill];
        self.walk(disk, &mut position, tail.len(), Some(tail))
    }

    pub fn open<'a>(&mut self, disk: &mut dyn Disk, path: &'a str, how: Open) -> Result<File<'a>> {
        let (parent, name) = self.resolve(disk, path, 0)?;
        let mut file = Self::new_file(FILE, parent, name);
        file.writes = how != Open::Read;
        if file.writes && self.read_only {
            return Err(Error::ReadOnly);
        }
        match self.find(disk, parent, name)? {
            Some(record) if record.kind != FILE => return Err(Error::WrongKind),
            Some(record) => {
                file.id = record.id;
                if how != Open::Replace {
                    self.load(disk, &record, &mut file)?;
                    file.changed = false;
                }
            }
            None if how == Open::Read => return Err(Error::NotFound),
            None => file.id = self.new_id(disk)?,
        }
        let mut slot = MAX_OPEN;
        for (n, s) in self.slots.iter().enumerate() {
            if s.is_open {
                if s.id == file.id && (s.writes || file.writes) {
                    return Err(Error::Busy);
                }
            } else if slot == MAX_OPEN || s.id == file.id {
                slot = n;
            }
        }
        let s = self.slots.get_mut(slot).ok_or(Error::TooManyOpen)?;
        if file.writes {
            let last = file.extents().last().map(|e| e.start + e.count - 1);
            file.fresh = s.id == file.id && last.is_some_and(|b| u32::from(b) == s.block);
        }
        *s = Slot {
            id: file.id,
            parent,
            is_open: true,
            writes: file.writes,
            block: NO_BLOCK,
        };
        (file.slot, file.mount) = (slot, self.mounts);
        Ok(file)
    }

    fn check_open(&self, file: &File, writes: bool) -> Result<()> {
        if file.mount != self.mounts || file.writes != writes {
            return Err(Error::NotOpen);
        }
        Ok(())
    }

    /// Reads from the current position on. Returns how much, which is less than asked for only
    /// at the end of the file.
    pub fn read(&mut self, disk: &mut dyn Disk, file: &mut File, buf: &mut [u8]) -> Result<usize> {
        self.check_open(file, false)?;
        let content = self.units.content();
        let left = file.size(content).saturating_sub(file.position) as usize;
        let length = left.min(buf.len());
        let mut to = &mut buf[..length];
        while !to.is_empty() {
            let unit = file.position / content as u32;
            let from = file.position as usize % content;
            let n = to.len().min(content - from);
            let source = if unit < file.units {
                let block = file.block(unit >> self.units.per_block_bits());
                let at = Place {
                    block: block.ok_or(Error::Damaged)?,
                    unit: unit & (self.units.per_block() - 1),
                };
                self.units.load_data(disk, at, file.id)?;
                &self.units.buf
            } else {
                &file.unit
            };
            let (now, later) = to.split_at_mut(n);
            now.copy_from_slice(&source[from..from + n]);
            to = later;
            file.position += n as u32;
        }
        Ok(length)
    }

    /// Goes to a position, counted from the start. Only for reading.
    pub fn seek(&self, file: &mut File, position: u32) -> Result<()> {
        self.check_open(file, false)?;
        if position > file.size(self.units.content()) {
            return Err(Error::Outside);
        }
        file.position = position;
        Ok(())
    }

    /// Adds to the end of the file. The disk keeps it for sure after [`sync`](Self::sync) or
    /// [`close`](Self::close). After an error, the file can only be closed or discarded, and
    /// has what it had at its last `sync`.
    pub fn write(&mut self, disk: &mut dyn Disk, file: &mut File, mut data: &[u8]) -> Result<()> {
        self.check_open(file, true)?;
        file.changed |= !data.is_empty();
        while !data.is_empty() {
            let room = self.units.content() - file.fill;
            let (now, later) = data.split_at(room.min(data.len()));
            file.unit[file.fill..file.fill + now.len()].copy_from_slice(now);
            file.fill += now.len();
            data = later;
            if now.len() == room
                && let Err(e) = self.write_unit(disk, file)
            {
                self.forget(disk, file)?;
                return Err(e);
            }
        }
        Ok(())
    }

    /// Moves a full unit from the file's buffer to the disk.
    fn write_unit(&mut self, disk: &mut dyn Disk, file: &mut File) -> Result<()> {
        if !self.settled {
            self.commit(disk, None, 0)?;
        }
        let unit = file.units & (self.units.per_block() - 1);
        if unit == 0 {
            file.fresh = false;
        }
        loop {
            if !file.fresh {
                self.new_block(disk, file, unit)?;
            }
            let last = &file.extents[file.pieces - 1];
            let at = Place {
                block: (last.start + last.count - 1).into(),
                unit,
            };
            match self.units.store_data(disk, at, file.id, &mut file.unit) {
                // Worn out. It stays in the map, and another block takes over.
                Err(Error::Disk(DiskError::NotKept)) => file.fresh = false,
                Err(e) => return Err(e),
                Ok(()) => break,
            }
        }
        file.units += 1;
        file.fill = 0;
        Ok(())
    }

    /// Gives the file another last block, with the first `units` units of the current one.
    fn new_block(&mut self, disk: &mut dyn Disk, file: &mut File, units: u32) -> Result<()> {
        let last = file.extents().last();
        let old = last.map_or(NO_BLOCK, |e| u32::from(e.start + e.count - 1));
        // Whether the current one is only half full, or worn out.
        let replaces = file.block(file.units >> self.units.per_block_bits());
        let new = 'again: loop {
            let new = self.allocate(disk, old.wrapping_add(1), self.kept_back())?;
            for unit in 0..units {
                self.units
                    .load_data(disk, Place { block: old, unit }, file.id)?;
                self.writer.unit = self.units.buf;
                let at = Place { block: new, unit };
                let copy = &mut self.writer.unit;
                match self.units.store_data(disk, at, file.id, copy) {
                    Err(Error::Disk(DiskError::NotKept)) => continue 'again,
                    result => result?,
                }
            }
            break new as u16;
        };
        if replaces.is_some() {
            let last = &mut file.extents[file.pieces - 1];
            last.count -= 1;
            file.pieces -= usize::from(last.count == 0);
        }
        file.fresh = true;
        if let Some(last) = file.extents[..file.pieces].last_mut()
            && last.start + last.count == new
        {
            last.count += 1;
            return Ok(());
        }
        let Some(extent) = file.extents.get_mut(file.pieces) else {
            self.used.set(new.into(), false);
            return Err(Error::Full);
        };
        *extent = Extent {
            start: new,
            count: 1,
        };
        file.pieces += 1;
        Ok(())
    }

    /// Makes everything written so far safe against power cuts.
    pub fn sync(&mut self, disk: &mut dyn Disk, file: &mut File) -> Result<()> {
        self.check_open(file, true)?;
        if !file.changed {
            return Ok(());
        }
        // Since `open`, something else may have got this name.
        let mut replaced = 0;
        if let Some(other) = self.find(disk, file.parent, file.name)?
            && other.id != file.id
        {
            replaced = self.check_replace(&other)?;
        }
        if let Err(e) = self.commit(disk, Some(file), replaced) {
            if e != Error::Full {
                // Perhaps it is valid after all, so its blocks stay as they are.
                file.pieces = 0;
            }
            self.forget(disk, file)?;
            return Err(e);
        }
        file.changed = false;
        Ok(())
    }

    /// Does a [`sync`](Self::sync), and ends the use of the file also if that fails.
    pub fn close(&mut self, disk: &mut dyn Disk, mut file: File) -> Result<()> {
        if file.writes {
            self.sync(disk, &mut file)
                .inspect_err(|_| _ = self.forget(disk, &mut file))?;
        }
        self.check_open(&file, file.writes)?;
        let slot = &mut self.slots[file.slot];
        slot.is_open = false;
        if file.fresh
            && let Some(last) = file.extents().last()
        {
            slot.block = (last.start + last.count - 1).into();
        }
        Ok(())
    }

    /// Ends the use of the file, and drops what came after the last [`sync`](Self::sync).
    pub fn discard(&mut self, disk: &mut dyn Disk, mut file: File) -> Result<()> {
        self.forget(disk, &mut file)
    }

    fn forget(&mut self, disk: &mut dyn Disk, file: &mut File) -> Result<()> {
        if file.mount != self.mounts {
            return Ok(());
        }
        file.mount = self.mounts.wrapping_sub(1);
        self.slots[file.slot] = Slot::EMPTY;
        if file.writes {
            // The blocks that only this file knows are free again.
            let mut own = Map::EMPTY;
            file.collect(&mut own, true);
            let mut cursor = self.records();
            while let Some(record) = self.next(disk, &mut cursor)? {
                if record.id == file.id {
                    let mut known = Map::EMPTY;
                    self.collect(disk, &record, &mut known)?;
                    own.remove(&known);
                }
            }
            self.used.remove(&own);
        }
        Ok(())
    }

    // --- Whole files ---

    /// Creates a file with this content, or replaces what it had.
    pub fn put(&mut self, disk: &mut dyn Disk, path: &str, data: &[u8]) -> Result<()> {
        self.add(disk, path, Open::Replace, data)
    }

    /// Adds to the end of a file, and creates it if it is not there.
    pub fn append(&mut self, disk: &mut dyn Disk, path: &str, data: &[u8]) -> Result<()> {
        self.add(disk, path, Open::Append, data)
    }

    fn add(&mut self, disk: &mut dyn Disk, path: &str, how: Open, data: &[u8]) -> Result<()> {
        let mut file = self.open(disk, path, how)?;
        self.write(disk, &mut file, data)?;
        self.close(disk, file)
    }

    /// Reads a whole file, and returns its length.
    pub fn get(&mut self, disk: &mut dyn Disk, path: &str, buf: &mut [u8]) -> Result<usize> {
        let mut file = self.open(disk, path, Open::Read)?;
        let result = if file.size(self.units.content()) as usize > buf.len() {
            Err(Error::BufferTooSmall)
        } else {
            self.read(disk, &mut file, buf)
        };
        self.close(disk, file)?;
        result
    }

    /// Copies a file, over another one if there is one. `other` is the volume that the copy
    /// goes to, or `None` for this one.
    pub fn copy(
        &mut self,
        disk: &mut dyn Disk,
        from: &str,
        mut other: Option<(&mut Fs, &mut dyn Disk)>,
        to: &str,
    ) -> Result<()> {
        let mut source = self.open(disk, from, Open::Read)?;
        let mut copy = || -> Result<()> {
            let mut target = match &mut other {
                Some((fs, disk)) => fs.open(*disk, to, Open::Replace)?,
                None => self.open(disk, to, Open::Replace)?,
            };
            loop {
                let mut part = [0; 64];
                let n = match self.read(disk, &mut source, &mut part) {
                    Ok(n) => n,
                    Err(e) => {
                        match &mut other {
                            Some((fs, disk)) => fs.discard(*disk, target)?,
                            None => self.discard(disk, target)?,
                        }
                        return Err(e);
                    }
                };
                match &mut other {
                    Some((fs, disk)) if n == 0 => return fs.close(*disk, target),
                    None if n == 0 => return self.close(disk, target),
                    Some((fs, disk)) => fs.write(*disk, &mut target, &part[..n])?,
                    None => self.write(disk, &mut target, &part[..n])?,
                }
            }
        };
        let result = copy();
        self.close(disk, source)?;
        result
    }

    // --- Names again ---

    /// Whether a file may take the place of this one. Returns its number.
    fn check_replace(&self, old: &Record) -> Result<u32> {
        if old.kind != FILE {
            return Err(Error::Exists);
        }
        self.check_closed(old.id)?;
        Ok(old.id)
    }

    /// Moves or renames a file or folder in one step. A file replaces another file.
    pub fn rename(&mut self, disk: &mut dyn Disk, from: &str, to: &str) -> Result<()> {
        let record = self.look_up(disk, from)?;
        self.check_closed(record.id)?;
        let (parent, name) = self.resolve(disk, to, record.id)?;
        let mut replaced = 0;
        if let Some(target) = self.find(disk, parent, name)? {
            if target.id == record.id {
                return Ok(());
            }
            if record.kind != FILE {
                return Err(Error::Exists);
            }
            replaced = self.check_replace(&target)?;
        }
        let mut file = Self::new_file(FILE, parent, name);
        self.load(disk, &record, &mut file)?;
        self.commit(disk, Some(&file), replaced)
    }

    pub fn create_dir(&mut self, disk: &mut dyn Disk, path: &str) -> Result<()> {
        let (parent, name) = self.resolve(disk, path, 0)?;
        if self.find(disk, parent, name)?.is_some() {
            return Err(Error::Exists);
        }
        let mut folder = Self::new_file(FOLDER, parent, name);
        folder.id = self.new_id(disk)?;
        self.commit(disk, Some(&folder), 0)
    }

    /// Deletes a file or an empty folder.
    pub fn remove(&mut self, disk: &mut dyn Disk, path: &str) -> Result<()> {
        let record = self.look_up(disk, path)?;
        self.check_closed(record.id)?;
        if self.child(disk, record.id, 0)?.is_some() {
            return Err(Error::NotEmpty);
        }
        self.commit(disk, None, record.id)
    }

    /// Prepares a list of what is directly in a folder. The path `""` is the volume itself.
    pub fn list(&mut self, disk: &mut dyn Disk, path: &str) -> Result<List> {
        let mut folder = 0;
        if !path.is_empty() {
            let record = self.look_up(disk, path)?;
            if record.kind != FOLDER {
                return Err(Error::WrongKind);
            }
            folder = record.id;
        }
        Ok(List { folder, last: 0 })
    }

    /// The next entry of a list, or `None` at its end. Between two calls, anything can be
    /// removed and created. What is there all the time comes exactly once.
    pub fn next_entry(&mut self, disk: &mut dyn Disk, list: &mut List) -> Result<Option<Entry>> {
        let Some(record) = self.child(disk, list.folder, list.last)? else {
            return Ok(None);
        };
        list.last = record.id;
        let mut entry = Entry {
            name: [0; MAX_NAME],
            length: record.name.min(MAX_NAME),
            is_folder: record.kind == FOLDER,
            size: record.size,
        };
        let name = &mut entry.name[..entry.length];
        self.walk(disk, &mut { record.rest }, name.len(), Some(name))?;
        Ok(Some(entry))
    }

    /// The entry of a folder with the lowest number above this one.
    fn child(&mut self, disk: &mut dyn Disk, folder: u32, above: u32) -> Result<Option<Record>> {
        let mut best: Option<Record> = None;
        let mut cursor = self.records();
        while let Some(record) = self.next(disk, &mut cursor)? {
            if record.parent == folder && record.id > above && best.is_none_or(|b| record.id < b.id)
            {
                best = Some(record);
            }
        }
        Ok(best)
    }

    /// The size of a file. A folder has size 0.
    pub fn size(&mut self, disk: &mut dyn Disk, path: &str) -> Result<u32> {
        Ok(self.look_up(disk, path)?.size)
    }

    /// How many bytes still fit, in whole blocks.
    pub fn space(&self) -> u32 {
        let blocks = self.free().saturating_sub(self.kept_back());
        (blocks << self.units.per_block_bits()) * self.units.content() as u32
    }
}
