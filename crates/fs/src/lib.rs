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
//!
//! A disk is a [`RamDisk`], a [`FlashDisk`], or what a driver brings. A [`Volume`] is a part of one,
//! and a disk itself. So files, and raw access by position, work on all of them.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicU32, Ordering};

mod disk;
mod flash;
mod log;
mod unit;
mod volume;

pub use disk::{Disk, DiskError, DiskInfo, RamDisk};
pub use flash::FlashDisk;
pub use unit::MAX_BLOCKS;
pub use volume::Volume;

use log::{Cursor, Extents, FILE, FOLDER, Log, Record, Writer};
use unit::{DATA, EMPTY_UNIT, Map, NONE, Unit, Units, copy, crc32};

/// The longest name of a file or folder, in bytes.
pub const MAX_NAME: usize = 64;
/// How many files can be open at the same time.
pub const MAX_OPEN: usize = 4;
/// In how many pieces a file can lie on the disk.
const MAX_EXTENTS: usize = 32;
/// How many pieces a file has at most before something is added. The rest is for the new ones.
const FEW_EXTENTS: usize = MAX_EXTENTS * 3 / 4;
/// How often one call brings pieces together, not counting tries that a bad block ended. Each time,
/// it copies up to two neighbouring pieces, so the work grows with their size.
const MAX_JOINS: usize = 4;
/// With so many free blocks more than are kept back, nobody looks whether they work.
const MANY_FREE: u32 = 16;
/// How many records a log gets before it moves.
const MAX_CHANGES: usize = 64;

/// How often any volume was mounted. So a file never fits another volume, or a later mount.
static MOUNTS: AtomicU32 = AtomicU32::new(0);

/// Why a call on a volume or a file did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)] // A whole register, and never 0, makes much smaller code.
pub enum Error {
    /// The disk reports a place outside of it. This and the next four are the [`DiskError`] with that name.
    DiskOutside = DiskError::Outside as u32,
    /// A position or length does not fit the units of the disk.
    DiskMisaligned = DiskError::Misaligned as u32,
    /// The disk took the data, and does not have it.
    DiskNotKept = DiskError::NotKept as u32,
    /// The disk is not there any more.
    DiskGone = DiskError::Gone as u32,
    /// The disk failed in another way.
    DiskFailed = DiskError::Failed as u32,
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
    /// The file was opened for something else, an earlier call on it failed, it belongs to
    /// another volume, or its volume was mounted again. Or no volume is mounted.
    NotOpen,
    /// The position is behind the end of the file.
    Outside,
    /// The file does not fit the buffer.
    BufferTooSmall,
    /// No room. A file can have 32 pieces, so in a volume with many holes this can come before
    /// [`Fs::space`] is 0.
    Full,
    /// The volume can only be read: it was mounted that way, or the disk failed when a mount had to repair what a
    /// power cut left.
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
}

impl Error {
    /// Whether this comes from the disk itself.
    pub fn is_disk(self) -> bool {
        self as u32 <= Self::DiskFailed as u32
    }
}

pub type Result<T, E = Error> = core::result::Result<T, E>;

/// What a file is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// The file has to be there.
    Read,
    /// Writes to the end of the file, and creates it if it is not there.
    Append,
    /// Gives the file new content. The old one stays until the first [`Fs::sync`].
    Replace,
}

/// An open file. End it with [`Fs::close`] or [`Fs::discard`], also after an error in
/// [`Fs::read`]. Otherwise it counts as open until the volume is mounted again.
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
    /// A new and empty file without a name.
    #[inline(never)] // It is needed in many places.
    fn new() -> Self {
        Self {
            name: &[],
            kind: FILE,
            id: 0,
            parent: 0,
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
    /// The check of its name, which is enough to find the same one.
    name: u32,
    is_open: bool,
    writes: bool,
    /// The block after the last one of the file, if that one can take more. Otherwise 0.
    next: u32,
}

impl Slot {
    const EMPTY: Self = Self {
        id: 0,
        parent: 0,
        name: 0,
        is_open: false,
        writes: false,
        next: 0,
    };
}

/// What [`Fs::list`] finds.
#[derive(Clone, Copy)]
pub struct Entry {
    name: [u8; MAX_NAME],
    length: usize,
    /// No two files or folders of a volume have the same one. It stays until the file is
    /// removed or replaced by another file. A volume that somebody made to do harm can have a
    /// folder inside itself. Who walks through all folders of such a volume has to stop when a
    /// number comes twice.
    pub number: u32,
    pub is_folder: bool,
    /// In bytes. A folder has 0.
    pub size: u32,
}

impl Entry {
    /// The name. Every name that was written with this package is valid UTF-8.
    pub fn name(&self) -> Option<&str> {
        core::str::from_utf8(self.name_bytes()).ok()
    }

    /// The name as it is in the volume, also if another program wrote one that is not UTF-8.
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
#[repr(C)] // The order makes smaller code: what is used often first, and buffers last.
pub struct Fs {
    read_only: bool,
    /// Whether the log on the disk is known to end where the state says. If not, it moves
    /// before anything else is written.
    settled: bool,
    /// A start found a log that is damaged.
    broken: bool,
    /// The block after the one that was taken last, so that all get their turn.
    turn: u32,
    /// The first unit of that block.
    new: u32,
    /// The highest number of a log that was ever seen here.
    newest: u32,
    last_id: u32,
    /// The number of this mount.
    mount: u32,
    cursor: Cursor,
    slots: [Slot; MAX_OPEN],
    log: Log,
    used: Map,
    /// Blocks that were tested since the mount, and work.
    proven: Map,
    units: Units,
    writer: Writer,
}

impl Default for Fs {
    fn default() -> Self {
        Self::new()
    }
}

/// The state together with its disk, for the time of one call.
struct Call<'a> {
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
            cursor: Cursor::EMPTY,
            used: Map::FULL,
            proven: Map::EMPTY,
            turn: 0,
            new: 0,
            newest: 0,
            last_id: 0,
            mount: 0,
            read_only: true,
            settled: false,
            broken: false,
            slots: [Slot::EMPTY; MAX_OPEN],
        }
    }

    fn on<'a>(&'a mut self, disk: &'a mut dyn Disk) -> Call<'a> {
        Call { fs: self, disk }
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

    /// Whether nothing can be written: nothing is mounted, or only for reading, or the volume
    /// asks for that, or a [`mount`](Self::mount) could not repair what a cut left.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether a file is open.
    pub fn is_in_use(&self) -> bool {
        self.slots.iter().any(|s| s.is_open)
    }

    /// The same as [`mount`](Self::mount), but never writes anything.
    pub fn mount_read_only(&mut self, disk: &mut dyn Disk) -> Result<()> {
        self.on(disk).start(true)
    }

    pub fn open<'a>(&mut self, disk: &mut dyn Disk, path: &'a str, how: Open) -> Result<File<'a>> {
        let mut file = File::new();
        self.on(disk).open(&mut file, path, how)?;
        Ok(file)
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
        let mut other = other.map(|(fs, disk)| Call { fs, disk });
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
    /// Each entry reads the whole log twice, so a long list is slow.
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
        (blocks << self.units.per_block_bits) * self.units.content() as u32
    }

    fn check_open(&self, file: &File, writes: bool) -> Result<()> {
        if file.mount != self.mount || file.writes != writes {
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

    /// Whether another open file has this name. It may not be on the disk yet.
    fn check_name(&self, file: &File) -> Result<()> {
        let name = crc32(0, file.name);
        let mut open = self.slots.iter().filter(|s| s.is_open && s.id != file.id);
        if open.any(|s| s.name == name && s.parent == file.parent) {
            return Err(Error::Busy);
        }
        Ok(())
    }
}

impl Call<'_> {
    fn reset(&mut self) -> Result<()> {
        let fs = &mut *self.fs;
        fs.log.clear();
        (fs.used, fs.proven) = (Map::EMPTY, Map::EMPTY);
        (fs.turn, fs.newest, fs.last_id) = (0, 0, 0);
        fs.mount = MOUNTS.fetch_add(1, Ordering::Relaxed);
        (fs.read_only, fs.settled, fs.broken) = (true, false, false);
        fs.slots = [Slot::EMPTY; MAX_OPEN];
        fs.units.start(&self.disk.info()?)?;
        // Nobody can take the blocks behind the end.
        (fs.units.blocks..MAX_BLOCKS as u32).for_each(|b| fs.used.set(b, true));
        Ok(())
    }

    fn format(&mut self) -> Result<()> {
        self.reset()?;
        // A log that is there must not win against the new one.
        self.find_log(NONE)?;
        self.fs.log.clear();
        // Behind the last number comes the first.
        self.fs.newest %= DATA - 1;
        self.fs.read_only = false;
        self.commit(None, 0)?;
        self.retire_others()
    }

    // --- Names ---

    /// Without this, a volume that cannot be read would look like an empty one.
    fn check_mounted(&self) -> Result<()> {
        if self.fs.log.is_empty() {
            return Err(Error::NotOpen);
        }
        Ok(())
    }

    /// Finds an entry in a folder by its name.
    fn find(&mut self, parent: u32, name: &[u8]) -> Result<bool> {
        self.check_mounted()?;
        self.rewind();
        while self.next()? {
            let record = &self.fs.cursor.record;
            if record.parent() == parent && record.name() == name.len() {
                let mut buf = [0; MAX_NAME];
                self.walk(name.len(), &mut buf)?;
                if buf.starts_with(name) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Finds the folder and the last name of a path for this file. Returns whether something
    /// is there already. The way must not lead through the folder `avoid`.
    fn place<'p>(&mut self, file: &mut File<'p>, path: &'p str, avoid: u32) -> Result<bool> {
        let mut names = path.as_bytes().split(|&b| b == b'/');
        while let Some(name) = names.next() {
            if !(1..=MAX_NAME).contains(&name.len()) || name == b"." || name == b".." {
                return Err(Error::BadName);
            }
            file.name = name;
            let is_there = self.find(file.parent, name)?;
            // Whether this was the last name.
            if names.size_hint().1 == Some(0) {
                return Ok(is_there);
            }
            let folder = self.fs.cursor.record;
            if !is_there {
                return Err(Error::NotFound);
            }
            if folder.kind() != FOLDER {
                return Err(Error::WrongKind);
            }
            if folder.id() == avoid {
                return Err(Error::BadName);
            }
            file.parent = folder.id();
        }
        Err(Error::BadName)
    }

    /// Goes to the record of what has this path.
    fn look_up(&mut self, path: &str) -> Result<Record> {
        if self.place(&mut File::new(), path, 0)? {
            Ok(self.fs.cursor.record)
        } else {
            Err(Error::NotFound)
        }
    }

    /// A number that no file has.
    fn new_id(&mut self) -> Result<u32> {
        for _ in 0..0xFFFF {
            self.fs.last_id = self.fs.last_id % 0xFFFF + 1;
            let id = self.fs.last_id;
            if !self.fs.slots.iter().any(|s| s.id == id) && !self.find_id(id)? {
                return Ok(id);
            }
        }
        Err(Error::Full)
    }

    /// Puts a file or folder on the disk under its name. A file replaces another file.
    fn save(&mut self, file: &File) -> Result<()> {
        self.fs.check_name(file)?;
        let mut replaced = 0;
        if self.find(file.parent, file.name)? {
            let old = self.fs.cursor.record;
            if old.id() != file.id {
                if old.kind() != FILE || file.kind != FILE {
                    return Err(Error::Exists);
                }
                replaced = old.id();
            }
        }
        self.commit(Some(file), replaced)
    }

    // --- Open files ---

    /// Takes over what the disk knows about the current file or folder.
    fn load_file(&mut self, file: &mut File) -> Result<()> {
        let record = self.fs.cursor.record;
        let content = self.fs.units.content();
        (file.id, file.kind) = (record.id(), record.kind());
        file.units = record.size() / content as u32;
        file.fill = record.size() as usize % content;
        file.changed = false;
        self.extents(&mut file.extents)?;
        self.walk(file.fill, &mut file.unit)
    }

    fn open<'p>(&mut self, file: &mut File<'p>, path: &'p str, how: Open) -> Result<()> {
        file.writes = how != Open::Read;
        if file.writes && self.fs.read_only {
            return Err(Error::ReadOnly);
        }
        if self.place(file, path, 0)? {
            let record = self.fs.cursor.record;
            file.id = record.id();
            if record.kind() != FILE {
                return Err(Error::WrongKind);
            }
            if how != Open::Replace {
                self.load_file(file)?;
            }
        } else if file.writes {
            file.id = self.new_id()?;
            self.fs.check_name(file)?;
        } else {
            return Err(Error::NotFound);
        }
        let (mut slot, mut next) = (MAX_OPEN, 0);
        for (n, s) in self.fs.slots.iter_mut().enumerate() {
            let is_same = s.id == file.id;
            if s.is_open {
                if is_same && (s.writes || file.writes) {
                    return Err(Error::Busy);
                }
                continue;
            }
            if is_same {
                next = s.next;
                *s = Slot::EMPTY;
            }
            // Each file has its own favorite place, so that a few files do not push each other
            // out.
            if slot == MAX_OPEN || n == file.id as usize % MAX_OPEN {
                slot = n;
            }
        }
        file.fresh = next != 0 && next == file.extents.last().wrapping_add(1);
        *self.fs.slots.get_mut(slot).ok_or(Error::TooManyOpen)? = Slot {
            id: file.id,
            parent: file.parent,
            name: crc32(0, file.name),
            is_open: true,
            writes: file.writes,
            next,
        };
        (file.slot, file.mount) = (slot, self.fs.mount);
        Ok(())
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
        let mut joins = 0;
        while joins < MAX_JOINS {
            // Only while the disk knows all of the file.
            if file.changed || data.is_empty() || file.extents.count <= FEW_EXTENTS {
                break;
            }
            match self.join(file) {
                Ok(true) => joins += 1,
                Ok(false) => break,
                // The next try goes to another place.
                Err(Error::DiskNotKept) => {}
                Err(e) => {
                    self.forget(file)?;
                    return Err(e);
                }
            }
        }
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
                    Err(Error::DiskNotKept) => {}
                    result => {
                        file.units += 1;
                        file.fill = 0;
                        return result;
                    }
                }
            }
            self.allocate(old.saturating_add(1), self.fs.kept_back())?;
            let block = self.fs.units.block_of(self.fs.new);
            let mut result = self.copy_units(old, unit, tag);
            file.fresh = result.is_ok();
            if result == Err(Error::DiskNotKept) {
                continue;
            }
            if result.is_ok() {
                if replaces {
                    file.extents.pop();
                }
                replaces = true;
                if !file.extents.push(block) {
                    result = Err(Error::Full);
                }
            }
            if result.is_err() {
                self.fs.used.set(block, false);
                return result;
            }
        }
    }

    /// Copies the first units of a block to the new one.
    fn copy_units(&mut self, from: u32, count: u32, tag: u32) -> Result<()> {
        for n in 0..count {
            self.load(self.fs.units.first_of(from) + n, tag)?;
            self.fs.writer.unit = self.fs.units.buf;
            self.store(self.fs.new + n, tag)?;
        }
        Ok(())
    }

    /// Brings two neighbouring pieces of a file together, or closer to it, where that copies the
    /// fewest blocks. The disk knows of it at the end. Returns whether there was room for it, or
    /// `DiskNotKept` if another try can go to a better place.
    fn join(&mut self, file: &mut File) -> Result<bool> {
        // Not needed for safety. The log would move at the end anyway, but this way there are
        // fewer erases.
        if !self.fs.settled {
            self.commit(None, 0)?;
        }
        let before = self.fs.used;
        let mut least = self.fs.free().saturating_sub(self.fs.kept_back()) + 1;
        let (mut first, mut to) = (0, 0);
        for n in 0..MAX_BLOCKS as u32 {
            // From the next one in turn, so that all get their turn.
            let place = (self.fs.turn + n) % MAX_BLOCKS as u32;
            let rows = file.extents.rows();
            for (n, (a, b)) in rows.iter().zip(rows.iter().skip(1)).enumerate() {
                let behind = place + (a >> 16);
                let (mut cost, mut room) = (b >> 16, behind..behind + 1);
                if a & 0xFFFF != place {
                    cost += a >> 16;
                    room = place..place + cost;
                }
                // Behind the first one, the second one can also follow in parts.
                if cost < least && room.all(|block| !before.has(block)) {
                    (least, first, to) = (cost, n + 1, place);
                }
            }
        }
        if first == 0 {
            return Ok(false);
        }
        let mut joined = Extents::EMPTY;
        let mut left = file.units;
        let mut last_moved = false;
        for (n, &row) in file.extents.rows().iter().enumerate() {
            for block in row & 0xFFFF..(row & 0xFFFF) + (row >> 16) {
                let units = left.min(self.fs.units.per_block());
                left -= units;
                let mut new = block;
                if (n + 1 == first || n == first) && (to == block || !self.fs.used.has(to)) {
                    new = to;
                    to += 1;
                }
                if new != block {
                    let tag = DATA | file.id;
                    let copied = self
                        .take(new)
                        .and_then(|()| self.copy_units(block, units, tag));
                    if let Err(e) = copied {
                        self.fs.used = before;
                        return match e {
                            // Worn out. It stays in the map until the next start.
                            Error::DiskNotKept => {
                                self.fs.used.set(new, true);
                                Err(e)
                            }
                            // Something can still be added to a file with a damaged unit.
                            Error::Damaged => Ok(false),
                            e => Err(e),
                        };
                    }
                }
                last_moved = new != block;
                joined.push(new);
            }
        }
        file.extents = joined;
        file.fresh |= last_moved;
        file.changed = true;
        self.sync(file)?;
        Ok(true)
    }

    fn sync(&mut self, file: &mut File) -> Result<()> {
        self.fs.check_open(file, true)?;
        if file.changed
            && let Err(e) = self.save(file)
        {
            if e.is_disk() {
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
        if file.writes {
            self.sync(file)?;
        }
        self.fs.check_open(file, file.writes)?;
        self.end(file);
        Ok(())
    }

    /// Notes that a file is not open any more, and whether its last block can take more.
    fn end(&mut self, file: &File) {
        if let Some(slot) = self.fs.slots.get_mut(file.slot) {
            slot.is_open = false;
            slot.next = 0;
            if file.fresh {
                slot.next = file.extents.last().wrapping_add(1);
            }
        }
    }

    fn forget(&mut self, file: &mut File) -> Result<()> {
        if file.mount != self.fs.mount {
            return Ok(());
        }
        file.mount = NONE;
        file.fresh &= !file.writes;
        self.end(file);
        if file.writes {
            // The blocks that only this file knows are free again.
            let mut own = Map::EMPTY;
            file.extents.each(|block| own.set(block, true));
            let mut known = Map::EMPTY;
            self.claim_id(file.id, &mut known)?;
            own.remove(&known);
            self.fs.used.remove(&own);
        }
        Ok(())
    }

    // --- Whole files ---

    fn add(&mut self, path: &str, how: Open, data: &[u8]) -> Result<()> {
        let mut file = File::new();
        self.open(&mut file, path, how)?;
        self.write(&mut file, data)?;
        self.close(&mut file)
    }

    fn get(&mut self, path: &str, buf: &mut [u8]) -> Result<usize> {
        let mut file = File::new();
        self.open(&mut file, path, Open::Read)?;
        let result = if file.size(self.fs.units.content()) as usize > buf.len() {
            Err(Error::BufferTooSmall)
        } else {
            self.read(&mut file, buf)
        };
        self.forget(&mut file)?;
        result
    }

    /// The volume that a copy goes to.
    fn target<'b>(&'b mut self, other: &'b mut Option<Call>) -> Call<'b> {
        match other {
            Some(other) => other.fs.on(other.disk),
            None => self.fs.on(self.disk),
        }
    }

    fn copy(&mut self, from: &str, other: &mut Option<Call>, to: &str) -> Result<()> {
        let (mut source, mut file) = (File::new(), File::new());
        self.open(&mut source, from, Open::Read)?;
        let mut result = self.target(other).open(&mut file, to, Open::Replace);
        let mut part = [0; 64];
        while result.is_ok() {
            result = match self.read(&mut source, &mut part) {
                Ok(0) => break,
                Ok(n) => {
                    let part = part.get(..n).unwrap_or(&[]);
                    self.target(other).write(&mut file, part)
                }
                Err(e) => Err(e),
            };
        }
        self.forget(&mut source)?;
        let mut target = self.target(other);
        if result.is_ok() {
            result = target.close(&mut file);
        } else {
            target.forget(&mut file)?;
        }
        result
    }

    // --- Names again ---

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let id = self.look_up(from)?.id();
        self.fs.check_closed(id)?;
        let mut file = File::new();
        self.place(&mut file, to, id)?;
        self.find_id(id)?;
        self.load_file(&mut file)?;
        self.save(&file)
    }

    fn create_dir(&mut self, path: &str) -> Result<()> {
        let mut folder = File::new();
        self.place(&mut folder, path, 0)?;
        folder.kind = FOLDER;
        folder.id = self.new_id()?;
        self.save(&folder)
    }

    fn remove(&mut self, path: &str) -> Result<()> {
        let id = self.look_up(path)?.id();
        self.fs.check_closed(id)?;
        if self.child(id, 0)? != 0 {
            return Err(Error::NotEmpty);
        }
        self.commit(None, id)
    }

    fn list(&mut self, path: &str) -> Result<List> {
        self.check_mounted()?;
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
        list.last = self.child(list.folder, list.last)?;
        if list.last == 0 || !self.find_id(list.last)? {
            // The end stays the end.
            list.last = NONE;
            return Ok(None);
        }
        let record = self.fs.cursor.record;
        let mut entry = Entry {
            name: [0; MAX_NAME],
            length: record.name().min(MAX_NAME),
            number: record.id(),
            is_folder: record.kind() == FOLDER,
            size: record.size(),
        };
        self.walk(entry.length, &mut entry.name)?;
        Ok(Some(entry))
    }

    /// The entry of a folder with the lowest number above this one, or 0.
    fn child(&mut self, folder: u32, above: u32) -> Result<u32> {
        let mut best = 0;
        self.rewind();
        while self.next()? {
            let record = &self.fs.cursor.record;
            let id = record.id();
            if record.parent() == folder && id > above && (best == 0 || id < best) {
                best = id;
            }
        }
        Ok(best)
    }
}
