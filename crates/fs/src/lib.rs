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

use log::{Extents, FILE, FOLDER, Log, Record, Writer};
use unit::{DATA, EMPTY_UNIT, Map, NONE, Unit, Units, copy};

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

/// An open file. End it with [`Fs::close`] or [`Fs::discard`]. Otherwise it counts as open
/// until the volume is mounted again.
#[must_use = "a file stays open until `close` or `discard`"]
pub struct File<'a> {
    name: &'a [u8],
    kind: u32,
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
    extents: Extents,
    /// What comes behind the whole units.
    fill: usize,
    unit: Unit,
}

impl<'a> File<'a> {
    fn new(kind: u32, parent: u32, name: &'a [u8]) -> Self {
        Self {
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
            extents: Extents::EMPTY,
            fill: 0,
            unit: EMPTY_UNIT,
        }
    }

    fn tail(&self) -> &[u8] {
        self.unit.get(..self.fill).unwrap_or(&[])
    }

    fn size(&self, content: usize) -> u32 {
        self.units * content as u32 + self.fill as u32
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
        block: NONE,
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
        self.name.get(..self.length).unwrap_or(&[])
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
    last_id: u32,
    mounts: u32,
    read_only: bool,
    /// Whether the log on the disk is known to end where the state says. If not, it moves
    /// before anything else is written.
    settled: bool,
    /// What a start found: a log that is damaged, and more than one log.
    broken: bool,
    others: bool,
    slots: [Slot; MAX_OPEN],
}

impl Default for Fs {
    fn default() -> Self {
        Self::new()
    }
}

/// The state together with its disk, for the time of one call.
struct Volume<'a> {
    fs: &'a mut Fs,
    disk: &'a mut dyn Disk,
}

impl Fs {
    /// A state for [`mount`](Self::mount) or [`format`](Self::format). It fits in a `static`.
    pub const fn new() -> Self {
        Self {
            units: Units::EMPTY,
            log: Log::EMPTY,
            writer: Writer::EMPTY,
            used: Map::EMPTY,
            turn: 0,
            newest: 0,
            last_id: 0,
            mounts: 0,
            read_only: true,
            settled: false,
            broken: false,
            others: false,
            slots: [Slot::EMPTY; MAX_OPEN],
        }
    }

    fn on<'a>(&'a mut self, disk: &'a mut dyn Disk) -> Volume<'a> {
        Volume { fs: self, disk }
    }

    /// Makes an empty volume. Everything on the disk is lost, but not wiped.
    pub fn format(&mut self, disk: &mut dyn Disk) -> Result<()> {
        self.on(disk).format()
    }

    /// Starts to use the volume on this disk, and finishes what a power cut interrupted. It
    /// never formats, and writes nothing if the last run ended well.
    pub fn mount(&mut self, disk: &mut dyn Disk) -> Result<()> {
        let mut volume = self.on(disk);
        volume.start(false)?;
        // Without this, nothing may be written. But everything can be read.
        if !volume.fs.read_only && volume.clean_up().is_err() {
            volume.fs.read_only = true;
        }
        Ok(())
    }

    /// The same, but never writes anything.
    pub fn mount_read_only(&mut self, disk: &mut dyn Disk) -> Result<()> {
        self.on(disk).start(true)
    }

    pub fn open<'a>(&mut self, disk: &mut dyn Disk, path: &'a str, how: Open) -> Result<File<'a>> {
        self.on(disk).open(path, how)
    }

    /// Reads from the current position on. Returns how much, which is less than asked for only
    /// at the end of the file.
    pub fn read(&mut self, disk: &mut dyn Disk, file: &mut File, buf: &mut [u8]) -> Result<usize> {
        self.on(disk).read(file, buf)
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
    pub fn write(&mut self, disk: &mut dyn Disk, file: &mut File, data: &[u8]) -> Result<()> {
        self.on(disk).write(file, data)
    }

    /// Makes everything written so far safe against power cuts.
    pub fn sync(&mut self, disk: &mut dyn Disk, file: &mut File) -> Result<()> {
        self.on(disk).sync(file)
    }

    /// Does a [`sync`](Self::sync), and ends the use of the file also if that fails.
    pub fn close(&mut self, disk: &mut dyn Disk, mut file: File) -> Result<()> {
        self.on(disk).close(&mut file)
    }

    /// Ends the use of the file, and drops what came after the last [`sync`](Self::sync).
    pub fn discard(&mut self, disk: &mut dyn Disk, mut file: File) -> Result<()> {
        self.on(disk).forget(&mut file)
    }

    /// Creates a file with this content, or replaces what it had.
    pub fn put(&mut self, disk: &mut dyn Disk, path: &str, data: &[u8]) -> Result<()> {
        self.on(disk).add(path, Open::Replace, data)
    }

    /// Adds to the end of a file, and creates it if it is not there.
    pub fn append(&mut self, disk: &mut dyn Disk, path: &str, data: &[u8]) -> Result<()> {
        self.on(disk).add(path, Open::Append, data)
    }

    /// Reads a whole file, and returns its length.
    pub fn get(&mut self, disk: &mut dyn Disk, path: &str, buf: &mut [u8]) -> Result<usize> {
        self.on(disk).get(path, buf)
    }

    /// Copies a file, over another one if there is one. `other` is the volume that the copy
    /// goes to, or `None` for this one.
    pub fn copy(
        &mut self,
        disk: &mut dyn Disk,
        from: &str,
        other: Option<(&mut Fs, &mut dyn Disk)>,
        to: &str,
    ) -> Result<()> {
        let mut other = match other {
            Some((fs, disk)) => Some(Volume { fs, disk }),
            None => None,
        };
        self.on(disk).copy(from, &mut other, to)
    }

    /// Moves or renames a file or folder in one step. A file replaces another file.
    pub fn rename(&mut self, disk: &mut dyn Disk, from: &str, to: &str) -> Result<()> {
        self.on(disk).rename(from, to)
    }

    pub fn create_dir(&mut self, disk: &mut dyn Disk, path: &str) -> Result<()> {
        self.on(disk).create_dir(path)
    }

    /// Deletes a file or an empty folder.
    pub fn remove(&mut self, disk: &mut dyn Disk, path: &str) -> Result<()> {
        self.on(disk).remove(path)
    }

    /// Prepares a list of what is directly in a folder. The path `""` is the volume itself.
    pub fn list(&mut self, disk: &mut dyn Disk, path: &str) -> Result<List> {
        self.on(disk).list(path)
    }

    /// The next entry of a list, or `None` at its end. Between two calls, anything can be
    /// removed and created. What is there all the time comes exactly once.
    pub fn next_entry(&mut self, disk: &mut dyn Disk, list: &mut List) -> Result<Option<Entry>> {
        self.on(disk).next_entry(list)
    }

    /// The size of a file. A folder has size 0.
    pub fn size(&mut self, disk: &mut dyn Disk, path: &str) -> Result<u32> {
        Ok(self.on(disk).look_up(path)?.size())
    }

    /// How many bytes still fit, in whole blocks.
    pub fn space(&self) -> u32 {
        let blocks = self.free().saturating_sub(self.kept_back());
        (blocks << self.units.per_block_bits()) * self.units.content() as u32
    }

    fn check_open(&self, file: &File, writes: bool) -> Result<()> {
        if file.mount != self.mounts || file.writes != writes {
            return Err(Error::NotOpen);
        }
        Ok(())
    }

    /// Whether this file is open, or for a folder one that is directly in it.
    fn check_closed(&self, id: u32) -> Result<()> {
        let mut open = self.slots.iter().filter(|s| s.is_open);
        if open.any(|s| s.id == id || s.parent == id) {
            return Err(Error::Busy);
        }
        Ok(())
    }

    /// Whether a file may take the place of this one. Returns its number.
    fn check_replace(&self, old: &Record) -> Result<u32> {
        if old.kind() != FILE {
            return Err(Error::Exists);
        }
        self.check_closed(old.id())?;
        Ok(old.id())
    }
}

impl Volume<'_> {
    fn reset(&mut self) -> Result<()> {
        let fs = &mut *self.fs;
        fs.log = Log::EMPTY;
        fs.used = Map::EMPTY;
        (fs.turn, fs.newest, fs.last_id) = (0, 0, 0);
        fs.mounts = fs.mounts.wrapping_add(1);
        (fs.read_only, fs.settled) = (true, false);
        (fs.broken, fs.others) = (false, false);
        fs.slots = [Slot::EMPTY; MAX_OPEN];
        fs.units.start(&self.disk.info()?)
    }

    fn format(&mut self) -> Result<()> {
        // A log that is there must not win against the new one.
        match self.start(true) {
            Err(Error::Disk(e)) => return Err(e.into()),
            Err(e @ (Error::TooSmall | Error::TooLarge)) => return Err(e),
            _ => {}
        }
        let newest = self.fs.newest;
        self.reset()?;
        (self.fs.newest, self.fs.read_only) = (newest, false);
        self.commit(None, 0)?;
        self.scan(0, true).map(drop)
    }

    // --- Names ---

    /// Finds an entry in a folder by its name.
    fn find(&mut self, parent: u32, name: &[u8]) -> Result<Option<Record>> {
        let mut cursor = self.records();
        while let Some(record) = self.next(&mut cursor)? {
            if record.parent() == parent && record.name() == name.len() {
                let mut buf = [0; MAX_NAME];
                self.walk(&mut { record.rest }, name.len(), &mut buf)?;
                if buf.starts_with(name) {
                    return Ok(Some(record));
                }
            }
        }
        Ok(None)
    }

    /// Splits a path into the number of its folder and the last name. The way must not lead
    /// through the folder `avoid`.
    fn resolve<'p>(&mut self, path: &'p str, avoid: u32) -> Result<(u32, &'p [u8])> {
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
            let folder = self.find(parent, name)?.ok_or(Error::NotFound)?;
            if folder.kind() != FOLDER {
                return Err(Error::WrongKind);
            }
            parent = folder.id();
            if parent == avoid {
                return Err(Error::BadName);
            }
            name = next;
        }
    }

    fn look_up(&mut self, path: &str) -> Result<Record> {
        let (parent, name) = self.resolve(path, 0)?;
        self.find(parent, name)?.ok_or(Error::NotFound)
    }

    /// A number that no file has.
    fn new_id(&mut self) -> Result<u32> {
        // There are far more numbers than a log can hold files.
        loop {
            self.fs.last_id = self.fs.last_id % 0xFFFF + 1;
            let id = self.fs.last_id;
            if !self.fs.slots.iter().any(|s| s.id == id) && self.find_id(id)?.is_none() {
                return Ok(id);
            }
        }
    }

    // --- Open files ---

    /// Takes over what the disk knows about a file or folder.
    fn load_file(&mut self, record: &Record, file: &mut File) -> Result<()> {
        let content = self.fs.units.content();
        (file.id, file.kind) = (record.id(), record.kind());
        file.units = record.size() / content as u32;
        file.fill = record.size() as usize % content;
        let mut position = record.rest;
        file.extents = self.extents(record, &mut position)?;
        self.walk(&mut position, file.fill, &mut file.unit)
    }

    fn open<'p>(&mut self, path: &'p str, how: Open) -> Result<File<'p>> {
        let (parent, name) = self.resolve(path, 0)?;
        let mut file = File::new(FILE, parent, name);
        file.writes = how != Open::Read;
        if file.writes && self.fs.read_only {
            return Err(Error::ReadOnly);
        }
        match self.find(parent, name)? {
            Some(record) if record.kind() != FILE => return Err(Error::WrongKind),
            Some(record) => {
                file.id = record.id();
                if how != Open::Replace {
                    self.load_file(&record, &mut file)?;
                    file.changed = false;
                }
            }
            None if how == Open::Read => return Err(Error::NotFound),
            None => file.id = self.new_id()?,
        }
        let mut slot = MAX_OPEN;
        for (n, s) in self.fs.slots.iter().enumerate() {
            if s.is_open {
                if s.id == file.id && (s.writes || file.writes) {
                    return Err(Error::Busy);
                }
            } else if slot == MAX_OPEN || s.id == file.id {
                slot = n;
            }
        }
        let s = self.fs.slots.get_mut(slot).ok_or(Error::TooManyOpen)?;
        let last = file.extents.last();
        file.fresh = s.id == file.id && last != NONE && last == s.block;
        *s = Slot {
            id: file.id,
            parent,
            is_open: true,
            writes: file.writes,
            // A reader changes nothing about the last block.
            block: if file.fresh && !file.writes {
                last
            } else {
                NONE
            },
        };
        (file.slot, file.mount) = (slot, self.fs.mounts);
        Ok(file)
    }

    fn read(&mut self, file: &mut File, buf: &mut [u8]) -> Result<usize> {
        self.fs.check_open(file, false)?;
        let content = self.fs.units.content();
        let mut done = 0;
        while let Some(to) = buf.get_mut(done..) {
            let left = file.size(content).saturating_sub(file.position) as usize;
            let from = file.position as usize % content;
            let n = to.len().min(content - from).min(left);
            if n == 0 {
                break;
            }
            let mut unit = file.position / content as u32;
            let mut source = &file.unit;
            if unit < file.units {
                for row in file.extents.rows() {
                    let units = self.fs.units.first_of(row >> 16);
                    if unit < units {
                        unit += self.fs.units.first_of(row & 0xFFFF);
                        break;
                    }
                    unit -= units;
                }
                self.load(unit, DATA | file.id)?;
                source = &self.fs.units.buf;
            }
            if let (Some(to), Some(from)) = (to.get_mut(..n), source.get(from..)) {
                copy(to, from);
            }
            done += n;
            file.position += n as u32;
        }
        Ok(done)
    }

    fn write(&mut self, file: &mut File, mut data: &[u8]) -> Result<()> {
        self.fs.check_open(file, true)?;
        file.changed |= !data.is_empty();
        let content = self.fs.units.content();
        while !data.is_empty() {
            let place = file.unit.get_mut(file.fill..content).unwrap_or(&mut []);
            copy(place, data);
            let n = place.len().min(data.len());
            file.fill += n;
            data = data.get(n..).unwrap_or(&[]);
            if file.fill == content
                && let Err(e) = self.write_unit(file)
            {
                self.forget(file)?;
                return Err(e);
            }
        }
        Ok(())
    }

    /// Moves a full unit from the file's buffer to the disk.
    fn write_unit(&mut self, file: &mut File) -> Result<()> {
        if !self.fs.settled {
            self.commit(None, 0)?;
        }
        let tag = DATA | file.id;
        // Its place inside a block.
        let unit = file.units & (self.fs.units.per_block() - 1);
        // Whether another block would take the place of the last one.
        let mut replaces = unit != 0;
        file.fresh &= replaces;
        loop {
            let old = file.extents.last();
            if file.fresh {
                self.fs.writer.unit = file.unit;
                match self.store(self.fs.units.first_of(old) + unit, tag) {
                    // Worn out. It stays in the map, and another block takes over.
                    Err(Error::Disk(DiskError::NotKept)) => {}
                    result => {
                        file.units += 1;
                        file.fill = 0;
                        return result;
                    }
                }
            }
            let new = self.allocate(old.wrapping_add(1), self.fs.kept_back())?;
            file.fresh = true;
            for n in 0..unit {
                self.load(self.fs.units.first_of(old) + n, tag)?;
                self.fs.writer.unit = self.fs.units.buf;
                match self.store(self.fs.units.first_of(new) + n, tag) {
                    Err(Error::Disk(DiskError::NotKept)) => file.fresh = false,
                    result => result?,
                }
            }
            if !file.fresh {
                continue;
            }
            if replaces {
                file.extents.pop();
            }
            replaces = true;
            if !file.extents.push(new) {
                self.fs.used.set(new, false);
                return Err(Error::Full);
            }
        }
    }

    fn sync(&mut self, file: &mut File) -> Result<()> {
        self.fs.check_open(file, true)?;
        if !file.changed {
            return Ok(());
        }
        // Since `open`, something else may have got this name.
        let mut replaced = 0;
        if let Some(other) = self.find(file.parent, file.name)?
            && other.id() != file.id
        {
            replaced = self.fs.check_replace(&other)?;
        }
        if let Err(e) = self.commit(Some(file), replaced) {
            if e != Error::Full {
                // Perhaps it is valid after all, so its blocks stay as they are.
                file.extents = Extents::EMPTY;
            }
            self.forget(file)?;
            return Err(e);
        }
        file.changed = false;
        Ok(())
    }

    fn close(&mut self, file: &mut File) -> Result<()> {
        if file.writes
            && let Err(e) = self.sync(file)
        {
            self.forget(file)?;
            return Err(e);
        }
        self.fs.check_open(file, file.writes)?;
        if let Some(slot) = self.fs.slots.get_mut(file.slot) {
            slot.is_open = false;
            if file.fresh {
                slot.block = file.extents.last();
            }
        }
        Ok(())
    }

    fn forget(&mut self, file: &mut File) -> Result<()> {
        if file.mount != self.fs.mounts {
            return Ok(());
        }
        file.mount = self.fs.mounts.wrapping_sub(1);
        if let Some(slot) = self.fs.slots.get_mut(file.slot) {
            *slot = Slot::EMPTY;
        }
        if file.writes {
            // The blocks that only this file knows are free again.
            let mut own = Map::EMPTY;
            file.extents.each(|block| own.set(block, true));
            if let Some(record) = self.find_id(file.id)? {
                let mut known = Map::EMPTY;
                self.claim_file(&record, &mut known)?;
                own.remove(&known);
            }
            self.fs.used.remove(&own);
        }
        Ok(())
    }

    // --- Whole files ---

    fn add(&mut self, path: &str, how: Open, data: &[u8]) -> Result<()> {
        let mut file = self.open(path, how)?;
        self.write(&mut file, data)?;
        self.close(&mut file)
    }

    fn get(&mut self, path: &str, buf: &mut [u8]) -> Result<usize> {
        let mut file = self.open(path, Open::Read)?;
        let result = if file.size(self.fs.units.content()) as usize > buf.len() {
            Err(Error::BufferTooSmall)
        } else {
            self.read(&mut file, buf)
        };
        self.forget(&mut file)?;
        result
    }

    /// The volume that a copy goes to.
    fn target<'b>(&'b mut self, other: &'b mut Option<Volume>) -> Volume<'b> {
        match other {
            Some(other) => other.fs.on(other.disk),
            None => self.fs.on(self.disk),
        }
    }

    fn copy(&mut self, from: &str, other: &mut Option<Volume>, to: &str) -> Result<()> {
        let mut source = self.open(from, Open::Read)?;
        let result = self.copy_file(&mut source, other, to);
        self.forget(&mut source)?;
        result
    }

    fn copy_file(&mut self, source: &mut File, other: &mut Option<Volume>, to: &str) -> Result<()> {
        let mut file = self.target(other).open(to, Open::Replace)?;
        let mut part = [0; 64];
        loop {
            let result = self.read(source, &mut part);
            let mut target = self.target(other);
            match result {
                Ok(0) => return target.close(&mut file),
                Ok(n) => target.write(&mut file, part.get(..n).unwrap_or(&[]))?,
                Err(e) => {
                    target.forget(&mut file)?;
                    return Err(e);
                }
            }
        }
    }

    // --- Names again ---

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let record = self.look_up(from)?;
        self.fs.check_closed(record.id())?;
        let (parent, name) = self.resolve(to, record.id())?;
        let mut replaced = 0;
        if let Some(target) = self.find(parent, name)? {
            if target.id() == record.id() {
                return Ok(());
            }
            if record.kind() != FILE {
                return Err(Error::Exists);
            }
            replaced = self.fs.check_replace(&target)?;
        }
        let mut file = File::new(FILE, parent, name);
        self.load_file(&record, &mut file)?;
        self.commit(Some(&file), replaced)
    }

    fn create_dir(&mut self, path: &str) -> Result<()> {
        let (parent, name) = self.resolve(path, 0)?;
        if self.find(parent, name)?.is_some() {
            return Err(Error::Exists);
        }
        let mut folder = File::new(FOLDER, parent, name);
        folder.id = self.new_id()?;
        self.commit(Some(&folder), 0)
    }

    fn remove(&mut self, path: &str) -> Result<()> {
        let record = self.look_up(path)?;
        self.fs.check_closed(record.id())?;
        if self.child(record.id(), 0)?.is_some() {
            return Err(Error::NotEmpty);
        }
        self.commit(None, record.id())
    }

    fn list(&mut self, path: &str) -> Result<List> {
        let mut folder = 0;
        if !path.is_empty() {
            let record = self.look_up(path)?;
            if record.kind() != FOLDER {
                return Err(Error::WrongKind);
            }
            folder = record.id();
        }
        Ok(List { folder, last: 0 })
    }

    fn next_entry(&mut self, list: &mut List) -> Result<Option<Entry>> {
        let Some(record) = self.child(list.folder, list.last)? else {
            return Ok(None);
        };
        list.last = record.id();
        let mut entry = Entry {
            name: [0; MAX_NAME],
            length: record.name().min(MAX_NAME),
            is_folder: record.kind() == FOLDER,
            size: record.size(),
        };
        self.walk(&mut { record.rest }, entry.length, &mut entry.name)?;
        Ok(Some(entry))
    }

    /// The entry of a folder with the lowest number above this one.
    fn child(&mut self, folder: u32, above: u32) -> Result<Option<Record>> {
        let mut best: Option<Record> = None;
        let mut cursor = self.records();
        while let Some(record) = self.next(&mut cursor)? {
            let id = record.id();
            if record.parent() == folder && id > above && best.is_none_or(|b| id < b.id()) {
                best = Some(record);
            }
        }
        Ok(best)
    }
}
