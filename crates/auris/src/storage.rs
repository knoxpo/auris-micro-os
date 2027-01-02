//! Files and folders in volumes, which are named parts of flash or RAM. With the feature `storage`, which
//! `auris build` turns on for a project that has a volume in `auris.toml`:
//!
//! ```toml
//! [storage.data]
//! on = "flash"
//! size = "256 KiB"
//!
//! [storage.scratch]
//! on = "ram"
//! size = "8 KiB"
//! ```
//!
//! [`storage!`](crate::storage!) makes the module `storage` of the program from it:
//!
//! ```ignore
//! auris::storage!(); // once, at the top of the program
//! use storage::Open;
//!
//! let disk = storage::mount!(&cx, "data")?; // or "scratch", and the rest stays the same
//!
//! let mut file = disk.open(&cx, "log.txt", Open::Append)?;
//! file.write(b"started\n")?;
//! file.sync()?; // from here on, it survives a power cut
//! file.close()?;
//! ```
//!
//! After a power cut, a file has what it had at its last `sync` or `close`. Several threads can use one volume,
//! and each call waits for its turn. A file has one writer or several readers, otherwise there is [`Error::Busy`].
//! Calls that write to flash can take a few hundred milliseconds if erases are due.
//!
//! **Nothing is encrypted.** Whoever can read the flash can read every file.

use core::{
    ptr,
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};

use auris_fs::{Disk, Fs, RamDisk};
pub use auris_fs::{Entry, Error, MAX_NAME, MAX_OPEN, Open, Result};

use crate::{Deadline, Mutex, ThreadCx};

/// A volume of `auris.toml`. `storage::volume!("data")` gives it.
///
/// Its own calls read and write by position, without files. Use one way or the other for a volume: what was written
/// by position is no volume with files, and then [`mount`](Self::mount) returns [`Error::Unknown`].
pub struct Volume {
    state: Mutex<State>,
    place: Place,
    size: u32,
}

struct State {
    fs: Fs,
    is_mounted: bool,
    /// Whether the memory of a volume in RAM has been erased since the start.
    is_erased: bool,
}

/// The first module that used flash. A second `auris::storage!` in the program, such as in its library, has volumes
/// of its own for the same places. Both would write there without knowing of each other, so it gets
/// [`Error::Busy`].
static MODULE: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());

enum Place {
    /// From the start of the part for volumes, and the module that it belongs to.
    Flash(u32, &'static u8),
    Ram(&'static dyn Memory),
}

/// The memory of a volume, whatever its size is.
trait Memory: Sync {
    fn with(&self, cx: &ThreadCx, work: &mut dyn FnMut(&mut [u8]));
}

impl<const N: usize> Memory for Mutex<[u8; N]> {
    fn with(&self, cx: &ThreadCx, work: &mut dyn FnMut(&mut [u8])) {
        // Only the holder of the volume comes here, so it never waits.
        if let Ok(mut memory) = self.lock(cx, Deadline::NEVER) {
            work(&mut *memory);
        }
    }
}

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
use auris_start_esp32::storage::with as with_flash;

/// So that a program also compiles for the computer, which has no such flash.
#[cfg(not(all(feature = "esp32", target_arch = "xtensa")))]
fn with_flash(
    _: &ThreadCx,
    _: u32,
    _: u32,
    _: &mut dyn FnMut(&mut dyn Disk),
) -> Result<(), auris_fs::DiskError> {
    Err(auris_fs::DiskError::Gone)
}

impl Volume {
    const fn new(place: Place, size: u32) -> Self {
        let state = State {
            fs: Fs::new(),
            is_mounted: false,
            is_erased: false,
        };
        Self {
            state: Mutex::new(state),
            place,
            size,
        }
    }

    #[doc(hidden)]
    pub const fn __in_flash(start: u32, size: u32, module: &'static u8) -> Self {
        Self::new(Place::Flash(start, module), size)
    }

    #[doc(hidden)]
    pub const fn __in_ram<const N: usize>(memory: &'static Mutex<[u8; N]>) -> Self {
        Self::new(Place::Ram(memory), N as u32)
    }

    /// Lets one thread at a time use the volume.
    #[inline(never)]
    fn call(
        &self,
        cx: &ThreadCx,
        work: &mut dyn FnMut(&mut State, &mut dyn Disk),
    ) -> Result<(), Error> {
        let Ok(mut state) = self.state.lock(cx, Deadline::NEVER) else {
            unreachable!("it waits for as long as it takes");
        };
        match self.place {
            Place::Flash(start, module) => {
                let module = ptr::from_ref(module).cast_mut();
                let first = MODULE.compare_exchange(ptr::null_mut(), module, Relaxed, Relaxed);
                if first.is_err_and(|first| first != module) {
                    return Err(Error::Busy);
                }
                with_flash(cx, start, self.size, &mut |disk| work(&mut state, disk))?;
            }
            Place::Ram(memory) => memory.with(cx, &mut |memory| {
                let mut disk = match state.is_erased {
                    true => RamDisk::again(memory),
                    false => RamDisk::new(memory),
                };
                state.is_erased = true;
                work(&mut state, &mut disk);
            }),
        }
        Ok(())
    }

    fn with<R>(
        &self,
        cx: &ThreadCx,
        mut work: impl FnMut(&mut State, &mut dyn Disk) -> Result<R>,
    ) -> Result<R> {
        let mut result = Err(Error::DiskGone);
        self.call(cx, &mut |state, disk| result = work(state, disk))?;
        result
    }

    /// The same for work on files. After a [`format`](Self::format) that failed, nothing may use them.
    fn files<R>(
        &self,
        cx: &ThreadCx,
        mut work: impl FnMut(&mut State, &mut dyn Disk) -> Result<R>,
    ) -> Result<R> {
        self.with(cx, |state, disk| match state.is_mounted {
            true => work(state, disk),
            false => Err(Error::NotOpen),
        })
    }

    /// The files of this volume. Any thread may ask for them, as often as it likes.
    ///
    /// A volume that is blank is new, and gets ready for files. Nothing else is ever erased: if there is something
    /// other than files of Auris, or if they are damaged, this returns an error, and only [`format`](Self::format)
    /// makes the volume usable again.
    ///
    /// Never use it for a volume that is written by position. If only a few of its first 256 bytes were ever
    /// written, that can look the same as a first start that a power cut interrupted, and then they are erased.
    pub fn mount(&'static self, cx: &ThreadCx) -> Result<Files> {
        self.with(cx, |state, disk| {
            // One that the disk did not let it repair gets another try.
            if !state.is_mounted || state.fs.is_read_only() && !state.fs.is_in_use() {
                state.is_mounted = false;
                match state.fs.mount(disk) {
                    Err(Error::Blank) => state.fs.format(disk)?,
                    other => other?,
                }
                state.is_mounted = true;
            }
            Ok(Files { volume: self })
        })
    }

    /// Its files, if the program uses it for files. The shell must not mount a volume itself: one that is blank would
    /// become a volume with files, although the program may use it by position.
    #[cfg(feature = "shell")]
    fn mounted(&'static self, cx: &ThreadCx) -> Result<Option<Files>> {
        self.with(cx, |state, _| {
            Ok(state.is_mounted.then_some(Files { volume: self }))
        })
    }

    /// Makes an empty volume for files. **Everything in it is lost.** A file that is open cannot be used any more.
    pub fn format(&'static self, cx: &ThreadCx) -> Result<Files> {
        self.with(cx, |state, disk| {
            state.is_mounted = false;
            state.fs.format(disk)?;
            state.is_mounted = true;
            Ok(Files { volume: self })
        })
    }

    /// In bytes.
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Reads from this position. It and the length are multiples of 4.
    pub fn read(&self, cx: &ThreadCx, at: u32, buf: &mut [u8]) -> Result<()> {
        self.with(cx, |_, disk| Ok(disk.read(at.into(), buf)?))
    }

    /// Writes to this position. It and the length are multiples of 4, and the place has to be erased before.
    /// [`Error::Busy`] if the volume is in use for files.
    pub fn write(&self, cx: &ThreadCx, at: u32, data: &[u8]) -> Result<()> {
        self.with(cx, |state, disk| {
            state.no_files()?;
            disk.write(at.into(), data)?;
            Ok(disk.sync()?)
        })
    }

    /// Erases whole blocks, which have 4096 bytes in flash and 512 in RAM. [`Error::Busy`] if the volume is in use
    /// for files.
    pub fn erase(&self, cx: &ThreadCx, at: u32, length: u32) -> Result<()> {
        self.with(cx, |state, disk| {
            state.no_files()?;
            disk.erase(at.into(), length.into())?;
            Ok(disk.sync()?)
        })
    }
}

impl State {
    fn no_files(&self) -> Result<()> {
        if self.is_mounted {
            return Err(Error::Busy);
        }
        Ok(())
    }
}

/// The files and folders of a volume. `storage::mount!(&cx, "data")` gives them.
///
/// A path is a name, or names of folders with `/` between them, as `docs/a.txt`. A name has at most [`MAX_NAME`]
/// bytes.
#[derive(Clone, Copy)]
pub struct Files {
    volume: &'static Volume,
}

impl Files {
    /// Opens a file. At most [`MAX_OPEN`] can be open in a volume at a time.
    pub fn open<'a>(&self, cx: &'a ThreadCx, path: &'a str, how: Open) -> Result<File<'a>> {
        let file = (self.volume).files(cx, |state, disk| state.fs.open(disk, path, how))?;
        Ok(File {
            cx,
            volume: self.volume,
            file: Some(file),
        })
    }

    /// Creates a file with this content, or replaces what it had. After a power cut, it has the old or the new
    /// content.
    pub fn put(&self, cx: &ThreadCx, path: &str, data: &[u8]) -> Result<()> {
        (self.volume).files(cx, |state, disk| state.fs.put(disk, path, data))
    }

    /// Reads a whole file, and returns its length. [`Error::BufferTooSmall`] if it does not fit.
    pub fn get(&self, cx: &ThreadCx, path: &str, buf: &mut [u8]) -> Result<usize> {
        (self.volume).files(cx, |state, disk| state.fs.get(disk, path, buf))
    }

    /// Adds to the end of a file, and creates it if it is not there.
    pub fn append(&self, cx: &ThreadCx, path: &str, data: &[u8]) -> Result<()> {
        (self.volume).files(cx, |state, disk| state.fs.append(disk, path, data))
    }

    /// Copies a file, also to another volume, over another file if there is one.
    pub fn copy(&self, cx: &ThreadCx, from: &str, other: &Files, to: &str) -> Result<()> {
        let (here, there) = (self.volume, other.volume);
        if ptr::eq(here, there) {
            return here.files(cx, |state, disk| state.fs.copy(disk, from, None, to));
        }
        let copy = |a: &mut State, disk: &mut dyn Disk, b: &mut State, other: &mut dyn Disk| {
            a.fs.copy(disk, from, Some((&mut b.fs, other)), to)
        };
        // Every thread takes two volumes in the same order, or two threads could wait for each other.
        if ptr::from_ref(here) < ptr::from_ref(there) {
            here.files(cx, |a, disk| {
                there.files(cx, |b, other| copy(a, disk, b, other))
            })
        } else {
            there.files(cx, |b, other| {
                here.files(cx, |a, disk| copy(a, disk, b, other))
            })
        }
    }

    /// Moves or renames a file or a folder, whole or not at all. A file replaces another file.
    pub fn rename(&self, cx: &ThreadCx, from: &str, to: &str) -> Result<()> {
        (self.volume).files(cx, |state, disk| state.fs.rename(disk, from, to))
    }

    /// Makes a folder.
    pub fn create_dir(&self, cx: &ThreadCx, path: &str) -> Result<()> {
        (self.volume).files(cx, |state, disk| state.fs.create_dir(disk, path))
    }

    /// Deletes a file or an empty folder.
    pub fn remove(&self, cx: &ThreadCx, path: &str) -> Result<()> {
        (self.volume).files(cx, |state, disk| state.fs.remove(disk, path))
    }

    /// What is directly in a folder. The path `""` is the volume itself. Files can come and go meanwhile.
    pub fn list<'a>(&self, cx: &'a ThreadCx, path: &str) -> Result<List<'a>> {
        let list = (self.volume).files(cx, |state, disk| state.fs.list(disk, path))?;
        Ok(List {
            cx,
            volume: self.volume,
            list: Some(list),
        })
    }

    /// The size of a file. A folder has size 0.
    pub fn size(&self, cx: &ThreadCx, path: &str) -> Result<u32> {
        (self.volume).files(cx, |state, disk| state.fs.size(disk, path))
    }

    /// Whether the volume can only be read, because the disk failed when a mount had to repair what a power cut left.
    /// [`Volume::mount`] tries that again once no file is open.
    pub fn is_read_only(&self, cx: &ThreadCx) -> Result<bool> {
        (self.volume).files(cx, |state, _| Ok(state.fs.is_read_only()))
    }

    /// How many bytes still fit.
    pub fn space(&self, cx: &ThreadCx) -> Result<u32> {
        (self.volume).files(cx, |state, _| Ok(state.fs.space()))
    }
}

/// An open file. End it with [`close`](Self::close). One that is only dropped loses what came after its last
/// [`sync`](Self::sync).
pub struct File<'a> {
    cx: &'a ThreadCx,
    volume: &'static Volume,
    /// Empty only while it goes away.
    file: Option<auris_fs::File<'a>>,
}

impl<'a> File<'a> {
    fn with<R>(
        &mut self,
        mut work: impl FnMut(&mut Fs, &mut dyn Disk, &mut auris_fs::File<'a>) -> Result<R>,
    ) -> Result<R> {
        let file = self.file.as_mut().ok_or(Error::NotOpen)?;
        (self.volume).files(self.cx, |state, disk| work(&mut state.fs, disk, file))
    }

    /// Reads from the current position on. Returns how much, which is less than asked for only at the end of the
    /// file.
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.with(|fs, disk, file| fs.read(disk, file, buf))
    }

    /// Goes to a position, counted from the start. Only for reading.
    pub fn seek(&mut self, position: u32) -> Result<()> {
        self.with(|fs, _, file| fs.seek(file, position))
    }

    /// Adds to the end of the file. After an error, the file can only be closed, and has what it had at its last
    /// [`sync`](Self::sync).
    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        self.with(|fs, disk, file| fs.write(disk, file, data))
    }

    /// Makes everything written so far safe against power cuts.
    pub fn sync(&mut self) -> Result<()> {
        self.with(|fs, disk, file| fs.sync(disk, file))
    }

    /// Does a [`sync`](Self::sync), and ends the use of the file also if that fails.
    pub fn close(mut self) -> Result<()> {
        self.end(Fs::close)
    }

    fn end(&mut self, how: fn(&mut Fs, &mut dyn Disk, auris_fs::File) -> Result<()>) -> Result<()> {
        let mut file = self.file.take();
        (self.volume).files(self.cx, |state, disk| match file.take() {
            Some(file) => how(&mut state.fs, disk, file),
            None => Ok(()),
        })
    }
}

impl Drop for File<'_> {
    fn drop(&mut self) {
        if self.file.is_some() {
            let _ = self.end(Fs::discard);
        }
    }
}

/// What is in a folder. It ends after an error.
pub struct List<'a> {
    cx: &'a ThreadCx,
    volume: &'static Volume,
    list: Option<auris_fs::List>,
}

impl Iterator for List<'_> {
    type Item = Result<Entry>;

    fn next(&mut self) -> Option<Self::Item> {
        let list = self.list.as_mut()?;
        let next = (self.volume).files(self.cx, |state, disk| state.fs.next_entry(disk, list));
        if !matches!(next, Ok(Some(_))) {
            self.list = None;
        }
        next.transpose()
    }
}

/// The commands of the shell for files. `auris::storage!` uses it, with the name of each volume.
#[doc(hidden)]
#[macro_export]
macro_rules! __storage_commands {
    ($($name:literal => $volume:ident),* $(,)?) => {
        $crate::__if_shell! {
            #[allow(dead_code)]
            static __LIST: $crate::storage::__commands::List = &[$(($name, &$volume)),*];

            /// What `auris::tree!` shows in `/mnt`, and its three commands for files.
            #[doc(hidden)]
            #[allow(dead_code)]
            pub mod __tree {
                pub const MNT: &[$crate::tree::__Entry<$crate::tree::__Key>] = &[$(
                    $crate::tree::__Entry::new($name, $crate::tree::__Node::Outside($crate::tree::__Key::Files))
                ),*];
                // Not a closure: the linker would take it for a part of the kernel, which is in instruction memory,
                // because its name has the types of its arguments.
                pub fn files(
                    how: $crate::tree::__Look,
                    cx: &$crate::ThreadCx,
                    out: &mut $crate::shell::Out,
                    path: &str,
                ) -> $crate::shell::Result {
                    $crate::storage::__commands::look(how, cx, out, super::__LIST, path)
                }
            }

            /// Lists a folder, such as data or data/docs
            #[allow(dead_code)]
            #[$crate::command]
            pub fn ls(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, folder: &str) -> $crate::shell::Result {
                $crate::storage::__commands::ls(cx, out, __LIST, folder)
            }

            /// Shows a file
            #[allow(dead_code)]
            #[$crate::command]
            pub fn cat(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, file: &str) -> $crate::shell::Result {
                $crate::storage::__commands::cat(cx, out, __LIST, file)
            }

            /// Gives a file this text as its whole content
            #[allow(dead_code)]
            #[$crate::command]
            pub fn write(
                cx: &$crate::ThreadCx,
                out: &mut $crate::shell::Out,
                file: &str,
                text: &str,
            ) -> $crate::shell::Result {
                $crate::storage::__commands::write(cx, out, __LIST, file, text)
            }

            /// Copies a file, over another one if it is there
            #[allow(dead_code)]
            #[$crate::command]
            pub fn cp(
                cx: &$crate::ThreadCx,
                out: &mut $crate::shell::Out,
                from: &str,
                to: &str,
            ) -> $crate::shell::Result {
                $crate::storage::__commands::cp(cx, out, __LIST, from, to)
            }

            /// Moves or renames in one volume
            #[allow(dead_code)]
            #[$crate::command]
            pub fn mv(
                cx: &$crate::ThreadCx,
                out: &mut $crate::shell::Out,
                from: &str,
                to: &str,
            ) -> $crate::shell::Result {
                $crate::storage::__commands::mv(cx, out, __LIST, from, to)
            }

            /// Deletes a file or an empty folder
            #[allow(dead_code)]
            #[$crate::command]
            pub fn rm(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, path: &str) -> $crate::shell::Result {
                $crate::storage::__commands::rm(cx, out, __LIST, path)
            }

            /// Makes a folder
            #[allow(dead_code)]
            #[$crate::command]
            pub fn mkdir(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, folder: &str) -> $crate::shell::Result {
                $crate::storage::__commands::mkdir(cx, out, __LIST, folder)
            }

            /// Lists the volumes, and how much is free
            #[allow(dead_code)]
            #[$crate::command]
            pub fn space(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out) -> $crate::shell::Result {
                $crate::storage::__commands::space(cx, out, __LIST)
            }
        }
    };
}

/// What the commands do. They reach the volumes in the list, and only those that the program uses for files.
#[cfg(feature = "shell")]
#[doc(hidden)]
pub mod __commands {
    use core::fmt::Write;

    use super::{Error, Files, Open, Volume};
    use crate::{
        ThreadCx,
        shell::{Error as Failed, Out, Result},
        tree::__Look as Look,
    };

    pub type List = &'static [(&'static str, &'static Volume)];

    /// The volume in front of the first `/`, and the path in it. Also with the name of the volume in the tree, as
    /// `/mnt/data/a.txt`.
    fn find<'p>(
        cx: &ThreadCx,
        out: &mut Out,
        list: List,
        path: &'p str,
    ) -> core::result::Result<(Files, &'p str), Failed> {
        let path = path.strip_prefix("/mnt/").unwrap_or(path);
        let (name, path) = path.split_once('/').unwrap_or((path, ""));
        let (_, volume) = (list.iter().find(|(n, _)| *n == name)).ok_or(
            "a path begins with a volume, such as data/a.txt. The command space lists them",
        )?;
        match volume.mounted(cx) {
            Ok(Some(files)) => Ok((files, path)),
            Ok(None) => Err("the program has not mounted this volume".into()),
            Err(e) => Err(failed(out, e)),
        }
    }

    fn failed(out: &mut Out, error: Error) -> Failed {
        let text = match error {
            Error::NotFound => "there is no such file or folder",
            Error::Exists => "there is something with this name already",
            Error::WrongKind => {
                "this is a folder where a file is needed, or a file where a folder is needed"
            }
            Error::NotEmpty => "the folder is not empty",
            Error::BadName => {
                "a name has 1 to 64 bytes, and is not . or .. A folder cannot be inside itself"
            }
            Error::Busy => "the program has this file open",
            Error::TooManyOpen => "the program has too many files open",
            Error::Full => "the volume is full",
            other => {
                let _ = writeln!(out, "storage: {other:?}");
                "the volume does not work"
            }
        };
        text.into()
    }

    /// Only what cannot steer a terminal.
    fn show(out: &mut Out, bytes: &[u8]) -> core::fmt::Result {
        for byte in bytes {
            match byte {
                b'\n' | b' '..=b'~' => out.write_char(char::from(*byte))?,
                _ => write!(out, "\\x{byte:02x}")?,
            }
        }
        Ok(())
    }

    pub fn ls(cx: &ThreadCx, out: &mut Out, list: List, path: &str) -> Result {
        let (files, path) = find(cx, out, list, path)?;
        for entry in files.list(cx, path).map_err(|e| failed(out, e))? {
            let entry = entry.map_err(|e| failed(out, e))?;
            if entry.is_folder {
                write!(out, "{:>8} ", "folder")?;
            } else {
                write!(out, "{:>8} ", entry.size)?;
            }
            show(out, entry.name_bytes())?;
            out.write_str("\n")?;
        }
        Ok(())
    }

    pub fn cat(cx: &ThreadCx, out: &mut Out, list: List, path: &str) -> Result {
        let (files, path) = find(cx, out, list, path)?;
        let mut file = (files.open(cx, path, Open::Read)).map_err(|e| failed(out, e))?;
        let (mut buf, mut last) = ([0; 64], b'\n');
        // The volume is free while this prints, because a slow cable would keep every other thread waiting.
        loop {
            let length = file.read(&mut buf).map_err(|e| failed(out, e))?;
            let Some(end) = buf[..length].last() else {
                break;
            };
            last = *end;
            show(out, &buf[..length])?;
        }
        if last != b'\n' {
            out.write_str("\n")?;
        }
        Ok(())
    }

    pub fn look(how: Look, cx: &ThreadCx, out: &mut Out, list: List, path: &str) -> Result {
        match how {
            Look::Ls => ls(cx, out, list, path),
            Look::Cat => cat(cx, out, list, path),
            Look::Stat => stat(cx, out, list, path),
        }
    }

    /// Says if it is a file or a folder, and how large it is.
    fn stat(cx: &ThreadCx, out: &mut Out, list: List, path: &str) -> Result {
        let (files, path) = find(cx, out, list, path)?;
        match files.list(cx, path) {
            Ok(_) => out.write_str("folder\n")?,
            Err(Error::WrongKind) => {
                let size = files.size(cx, path).map_err(|e| failed(out, e))?;
                writeln!(out, "file, {size} bytes")?;
            }
            Err(e) => return Err(failed(out, e)),
        }
        Ok(())
    }

    pub fn write(cx: &ThreadCx, out: &mut Out, list: List, path: &str, text: &str) -> Result {
        let (files, path) = find(cx, out, list, path)?;
        files
            .put(cx, path, text.as_bytes())
            .map_err(|e| failed(out, e))
    }

    pub fn cp(cx: &ThreadCx, out: &mut Out, list: List, from: &str, to: &str) -> Result {
        let (files, from) = find(cx, out, list, from)?;
        let (other, to) = find(cx, out, list, to)?;
        files.copy(cx, from, &other, to).map_err(|e| failed(out, e))
    }

    pub fn mv(cx: &ThreadCx, out: &mut Out, list: List, from: &str, to: &str) -> Result {
        let (files, from) = find(cx, out, list, from)?;
        let (other, to) = find(cx, out, list, to)?;
        if !core::ptr::eq(files.volume, other.volume) {
            return Err("this only works in one volume. Use cp, and then rm".into());
        }
        files.rename(cx, from, to).map_err(|e| failed(out, e))
    }

    pub fn rm(cx: &ThreadCx, out: &mut Out, list: List, path: &str) -> Result {
        let (files, path) = find(cx, out, list, path)?;
        files.remove(cx, path).map_err(|e| failed(out, e))
    }

    pub fn mkdir(cx: &ThreadCx, out: &mut Out, list: List, path: &str) -> Result {
        let (files, path) = find(cx, out, list, path)?;
        files.create_dir(cx, path).map_err(|e| failed(out, e))
    }

    pub fn space(cx: &ThreadCx, out: &mut Out, list: List) -> Result {
        for (name, volume) in list {
            write!(out, "{name:<16} ")?;
            match volume.mounted(cx) {
                Ok(Some(files)) => {
                    let free = files.space(cx).map_err(|e| failed(out, e))?;
                    writeln!(out, "{free} of {} bytes are free", volume.size())?;
                }
                Ok(None) => out.write_str("not mounted by the program\n")?,
                Err(e) => writeln!(out, "{e:?}")?,
            }
        }
        Ok(())
    }
}
