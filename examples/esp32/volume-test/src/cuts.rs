//! Writes files until a reset comes, and looks afterwards whether each one is whole.
//!
//! Each file says in its first bytes which file it is and which version, and the rest follows from
//! that. So a mix of two versions, or a file that ends early, is noticed.

use auris_fs::{Disk, Error, Fs, Open, Result};

/// The files with one version at a time, and behind them the log.
const NAMES: [&str; 4] = ["a", "b", "c", "folder/d"];
const LOG: usize = NAMES.len();
/// The log begins anew when it is this long.
const LONG: u32 = 40_000;
const LINE: usize = 64;

/// The versions of all files, and how many lines the log ever had.
pub type Versions = [u32; LOG + 1];

/// What survives a reset, but is not on the disk. A version is noted here before the work on it
/// begins, and once more after the call that keeps it has returned.
pub trait Notes {
    fn begin(&mut self, file: usize, version: u32);
    fn kept(&mut self, file: usize, version: u32);
}

/// Numbers for choices. They need not be good ones.
pub struct Rng(pub u32);

impl Rng {
    pub fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % n
    }
}

fn length(file: usize, version: u32) -> usize {
    // From 8 to about 6,000 bytes. Some are smaller than a unit, and some larger than a block.
    let mixed = (version * 31 + file as u32 * 7).wrapping_mul(0x9E37_79B1) >> 16;
    8 + (mixed % if version.is_multiple_of(3) { 200 } else { 6000 }) as usize
}

/// The bytes of a version from this position on.
fn fill(file: usize, version: u32, at: usize, buf: &mut [u8]) {
    for (n, byte) in (at..).zip(buf) {
        *byte = match n {
            0..4 => version.to_le_bytes()[n],
            4..8 => (file as u32).to_le_bytes()[n - 4],
            _ => (n * 7 + n / 251 + version as usize * 13 + file * 31) as u8,
        };
    }
}

fn line(number: u32) -> [u8; LINE] {
    core::array::from_fn(|n| match n {
        0..4 => number.to_le_bytes()[n],
        _ => (n as u32 * 5 + number * 3) as u8,
    })
}

/// Replaces a file part by part, and closes it.
fn replace(fs: &mut Fs, disk: &mut dyn Disk, path: &str, file: usize, version: u32) -> Result<()> {
    let mut open = fs.open(disk, path, Open::Replace)?;
    let length = length(file, version);
    let mut buf = [0; 300];
    for at in (0..length).step_by(buf.len()) {
        let part = &mut buf[..(length - at).min(300)];
        fill(file, version, at, part);
        if let Err(e) = fs.write(disk, &mut open, part) {
            fs.discard(disk, open)?;
            return Err(e);
        }
    }
    fs.close(disk, open)
}

/// Empties the volume, for [`work`].
pub fn prepare(fs: &mut Fs, disk: &mut dyn Disk) -> Result<()> {
    fs.format(disk)?;
    fs.mount(disk)?;
    fs.create_dir(disk, "folder")
}

/// Changes files, one call after the other. Returns only after an error.
pub fn work(
    fs: &mut Fs,
    disk: &mut dyn Disk,
    versions: &mut Versions,
    notes: &mut dyn Notes,
    rng: &mut Rng,
) -> Result<()> {
    loop {
        let file = rng.below(LOG as u32) as usize;
        let (name, version) = (NAMES[file], versions[file] + 1);
        match rng.below(8) {
            0..2 => {
                notes.begin(file, version);
                replace(fs, disk, name, file, version)?;
                notes.kept(file, version);
                versions[file] = version;
            }
            // The usual way to replace a file on other systems.
            2 => {
                notes.begin(file, version);
                replace(fs, disk, "new", file, version)?;
                fs.rename(disk, "new", name)?;
                notes.kept(file, version);
                versions[file] = version;
            }
            3 => match fs.copy(disk, name, None, "copy") {
                Ok(()) | Err(Error::NotFound) => {}
                Err(e) => return Err(e),
            },
            4 => match fs.remove(disk, "copy") {
                Ok(()) | Err(Error::NotFound) => {}
                Err(e) => return Err(e),
            },
            5 if rng.below(4) == 0 => fs.mount(disk)?,
            _ => {
                let number = versions[LOG] + 1;
                notes.begin(LOG, number);
                let size = match fs.size(disk, "log") {
                    Err(Error::NotFound) => 0,
                    size => size?,
                };
                if size >= LONG {
                    fs.put(disk, "log", &line(number))?;
                } else {
                    fs.append(disk, "log", &line(number))?;
                }
                notes.kept(LOG, number);
                versions[LOG] = number;
            }
        }
    }
}

/// Reads everything. Returns the versions that are there, or None if a file is not whole.
pub fn look(fs: &mut Fs, disk: &mut dyn Disk) -> Result<Option<Versions>> {
    let mut found = [0; LOG + 1];
    for folder in ["", "folder"] {
        let mut list = fs.list(disk, folder)?;
        while let Some(entry) = fs.next_entry(disk, &mut list)? {
            if entry.is_folder && folder.is_empty() && entry.name() == Some("folder") {
                continue;
            }
            let path = match (folder, entry.name()) {
                ("", Some(name)) => name,
                (_, Some("d")) => NAMES[3],
                _ => return Ok(None),
            };
            if path == "log" {
                let Some(last) = last_line(fs, disk, entry.size)? else {
                    return Ok(None);
                };
                found[LOG] = last;
                continue;
            }
            let Some((file, version)) = whole(fs, disk, path, entry.size as usize)? else {
                return Ok(None);
            };
            match NAMES.iter().position(|name| *name == path) {
                Some(named) if named == file => found[file] = version,
                None if path == "copy" || path == "new" => {}
                _ => return Ok(None),
            }
        }
    }
    Ok(Some(found))
}

/// Which file and version this is, if it is completely one.
fn whole(
    fs: &mut Fs,
    disk: &mut dyn Disk,
    path: &str,
    size: usize,
) -> Result<Option<(usize, u32)>> {
    let mut open = fs.open(disk, path, Open::Read)?;
    let (mut at, mut right) = (0, true);
    let (mut buf, mut wanted) = ([0; 256], [0; 256]);
    let (mut file, mut version) = (0, 0);
    loop {
        let n = fs.read(disk, &mut open, &mut buf)?;
        if at == 0 {
            let word = |at| u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
            (version, file) = (word(0), word(4) as usize);
            right = n >= 8 && file < LOG && size == length(file, version);
        }
        if n == 0 || !right {
            break;
        }
        fill(file, version, at, &mut wanted[..n]);
        right = buf[..n] == wanted[..n];
        at += n;
    }
    fs.close(disk, open)?;
    Ok((right && at == size).then_some((file, version)))
}

/// The number of the last line, if the log has whole lines, one after the other.
fn last_line(fs: &mut Fs, disk: &mut dyn Disk, size: u32) -> Result<Option<u32>> {
    let mut open = fs.open(disk, "log", Open::Read)?;
    let mut buf = [0; LINE];
    let (mut last, mut right) = (None, size.is_multiple_of(LINE as u32));
    for _ in 0..size / LINE as u32 {
        right &= fs.read(disk, &mut open, &mut buf)? == LINE;
        let number = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        right &= buf == line(number) && last.is_none_or(|last| number == last + 1);
        last = Some(number);
    }
    fs.close(disk, open)?;
    Ok(if right { last } else { None })
}
