//! Reads a storage volume from an image file, with the same code as a device. It never changes
//! the image. The format is in `docs/storage-format.md`.
#![forbid(unsafe_code)]

use auris_fs::{Disk, DiskError, DiskInfo, Error, Fs, Open};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
Reads a storage volume from an image file.

  auris-volume list <image> [--at <position>]
  auris-volume extract <image> <new folder> [--at <position>]

--at says where the volume starts in the image, as 0x200000 or 2097152.";

type Result<T, E = String> = std::result::Result<T, E>;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            // Somebody may close the other end early, as `head` does.
            _ = std::io::stdout().write_all(text.as_bytes());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<String> {
    let mut args: Vec<_> = args.iter().map(String::as_str).collect();
    let mut start = 0;
    if let Some(n) = args.iter().position(|a| *a == "--at") {
        start = args.get(n + 1).and_then(|a| number(a)).ok_or(HELP)?;
        args.drain(n..n + 2);
    }
    let (image, target) = match args[..] {
        ["list", image] => (image, None),
        ["extract", image, target] => (image, Some(Path::new(target))),
        _ => return Err(HELP.into()),
    };
    let data = fs::read(image).map_err(|e| format!("{image}: {e}"))?;
    let data = data
        .get(start..)
        .ok_or("the image ends before this position")?;
    let mut volume = Volume::find(data)?;
    let entries = volume.entries()?;
    match target {
        None => Ok(entries.iter().map(|e| format!("{e}\n")).collect()),
        Some(target) => volume.extract(&entries, target),
    }
}

fn number(text: &str) -> Option<usize> {
    match text.strip_prefix("0x") {
        Some(hex) => usize::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// A disk that can only be read.
struct Image<'a> {
    data: &'a [u8],
    info: DiskInfo,
}

impl Disk for Image<'_> {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(self.info)
    }
    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let from = usize::try_from(at).ok().and_then(|at| self.data.get(at..));
        let from = from.and_then(|d| d.get(..buf.len()));
        buf.copy_from_slice(from.ok_or(DiskError::Outside)?);
        Ok(())
    }
    fn write(&mut self, _: u64, _: &[u8]) -> Result<(), DiskError> {
        Err(DiskError::Failed)
    }
    fn erase(&mut self, _: u64, _: u64) -> Result<(), DiskError> {
        Err(DiskError::Failed)
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        Err(DiskError::Failed)
    }
}

struct Entry {
    path: String,
    is_folder: bool,
    size: u32,
}

impl std::fmt::Display for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if self.is_folder {
            write!(f, "{:>10}  {}/", "", self.path)
        } else {
            write!(f, "{:>10}  {}", self.size, self.path)
        }
    }
}

struct Volume<'a> {
    fs: Fs,
    disk: Image<'a>,
}

impl<'a> Volume<'a> {
    /// The image does not say how large its blocks are. But the head of a log does, and each
    /// log starts with a block.
    fn find(data: &'a [u8]) -> Result<Self> {
        let mut tried = BTreeSet::new();
        let mut error = Error::Unknown;
        for head in data
            .as_chunks::<256>()
            .0
            .iter()
            .filter(|unit| unit.starts_with(b"AUFS"))
        {
            let (unit, block, marks) = (head[5], head[6], head[7] == 1);
            let blocks = u32::from_le_bytes([head[12], head[13], head[14], head[15]]);
            if unit > 20 || block > 21 || !tried.insert((unit, block, marks, blocks)) {
                continue;
            }
            let info = DiskInfo {
                size: u64::from(blocks) << block,
                read_unit: 1,
                write_unit: if marks { 4 } else { 1 << unit },
                erase_unit: 1 << block,
                erases: marks,
            };
            if info.size > data.len() as u64 {
                error = Error::DiskOutside;
                continue;
            }
            let mut fs = Fs::new();
            let mut disk = Image { data, info };
            match fs.mount_read_only(&mut disk) {
                Ok(()) => return Ok(Self { fs, disk }),
                // What was found first is not always a real head, so the clearest error stays.
                Err(e) if error == Error::Unknown => error = e,
                Err(_) => {}
            }
        }
        Err(match error {
            Error::Unknown => "there is no storage volume here, or it is empty".into(),
            Error::DiskOutside => "the image ends before the volume does".into(),
            e => format!("this volume cannot be read: {e:?}"),
        })
    }

    /// Everything in the volume, each folder before what is in it.
    fn entries(&mut self) -> Result<Vec<Entry>> {
        let mut entries = Vec::new();
        let mut folders = vec![String::new()];
        let mut numbers = BTreeSet::new();
        while let Some(folder) = folders.pop() {
            let error = |e| format!("the folder {folder:?} cannot be read: {e:?}");
            let mut names = BTreeSet::new();
            let mut list = self.fs.list(&mut self.disk, &folder).map_err(error)?;
            while let Some(e) = self
                .fs
                .next_entry(&mut self.disk, &mut list)
                .map_err(error)?
            {
                let name = e.name().filter(|name| is_plain(name)).ok_or_else(|| {
                    format!(
                        "a name that no device writes: {:?}",
                        e.name_bytes().escape_ascii().to_string()
                    )
                })?;
                // Otherwise a folder could be inside itself, and this would not end.
                if !numbers.insert(e.number) {
                    return Err(format!("{name:?} is there twice"));
                }
                if !names.insert(name.to_owned()) {
                    return Err(format!("two entries have the name {name:?}"));
                }
                let path = match &folder[..] {
                    "" => name.to_owned(),
                    folder => format!("{folder}/{name}"),
                };
                if e.is_folder {
                    folders.push(path.clone());
                }
                entries.push(Entry {
                    path,
                    is_folder: e.is_folder,
                    size: e.size,
                });
            }
        }
        entries.sort_by(|a, b| a.path.split('/').cmp(b.path.split('/')));
        Ok(entries)
    }

    /// Copies everything to a new folder. Damaged files are named, and the others copied.
    fn extract(&mut self, entries: &[Entry], target: &Path) -> Result<String> {
        fs::create_dir(target).map_err(|e| format!("{}: {e}", target.display()))?;
        let mut bad = Vec::new();
        for entry in entries {
            let to: PathBuf = target.join(&entry.path);
            let error = |e| format!("{}: {e}", to.display());
            if entry.is_folder {
                fs::create_dir(&to).map_err(error)?;
                continue;
            }
            match self.content(&entry.path) {
                Ok(data) => File::create_new(&to)
                    .and_then(|mut f| f.write_all(&data))
                    .map_err(error)?,
                Err(e) => bad.push(format!("{} was not copied: {e:?}", entry.path)),
            }
        }
        if bad.is_empty() {
            Ok(format!("copied {} files and folders\n", entries.len()))
        } else {
            Err(bad.join("\n"))
        }
    }

    fn content(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        let mut file = self.fs.open(&mut self.disk, path, Open::Read)?;
        let (mut data, mut part) = (Vec::new(), [0; 4096]);
        let result = loop {
            match self.fs.read(&mut self.disk, &mut file, &mut part) {
                Ok(0) => break Ok(data),
                Ok(n) => data.extend_from_slice(&part[..n]),
                Err(e) => break Err(e),
            }
        };
        self.fs.discard(&mut self.disk, file)?;
        result
    }
}

/// An image can come from anywhere, so a name must not lead out of the target folder, and
/// must not control the terminal.
fn is_plain(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains(|c: char| c.is_control() || "/\\:".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use auris_fs::RamDisk;

    const BLOCK: usize = RamDisk::BLOCK;

    /// A volume with a few files, and one of these names.
    fn image(name: &str) -> Vec<u8> {
        let mut data = vec![0xFF; 32 * BLOCK];
        let (mut fs, mut disk) = (Fs::new(), RamDisk::new(&mut data));
        fs.format(&mut disk).unwrap();
        fs.create_dir(&mut disk, "docs").unwrap();
        fs.put(&mut disk, "docs/long", &[7; 3000]).unwrap();
        fs.put(&mut disk, "docs/empty", b"").unwrap();
        fs.put(&mut disk, name, b"hello").unwrap();
        data
    }

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("auris-volume-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).unwrap();
        folder
    }

    fn call(args: &[&str]) -> Result<String> {
        run(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn lists_and_copies_out() {
        let folder = folder("good");
        // As in a copy of the whole flash, with something before and after the volume.
        let all = [vec![0xAA; 4096], image("a.txt"), vec![0xFF; 777]].concat();
        let (file, out) = (folder.join("image"), folder.join("out"));
        let (file, out) = (file.to_str().unwrap(), out.to_str().unwrap());
        fs::write(file, &all).unwrap();

        let list = call(&["list", file, "--at", "0x1000"]).unwrap();
        assert_eq!(
            list,
            "         5  a.txt\n            docs/\n         0  docs/empty\n      3000  docs/long\n"
        );
        call(&["extract", file, out, "--at", "4096"]).unwrap();
        assert_eq!(fs::read(format!("{out}/a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(format!("{out}/docs/long")).unwrap(), [7; 3000]);
        assert_eq!(fs::read(format!("{out}/docs/empty")).unwrap(), b"");
        assert_eq!(fs::read(file).unwrap(), all);
        // Never over something that is there.
        assert!(call(&["extract", file, out, "--at", "4096"]).is_err());
        assert!(call(&["list", file, "--at", "9999999"]).is_err());
        assert!(call(&["list", file, "--at"]).is_err());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_file_does_not_stop_the_others() {
        let folder = folder("damaged");
        let mut data = image("a.txt");
        let n = data.windows(40).position(|w| w == [7; 40]).unwrap();
        data[n] = 0;
        let mut volume = Volume::find(&data).unwrap();
        let entries = volume.entries().unwrap();
        let out = folder.join("out");
        let error = volume.extract(&entries, &out).unwrap_err();
        assert_eq!(error, "docs/long was not copied: Damaged");
        assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"hello");
        assert!(!out.join("docs/long").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn strange_names_are_refused() {
        for name in ["..\\x", "C:x", "a\nb", "\x1b[2J"] {
            let data = image(name);
            assert!(Volume::find(&data).unwrap().entries().is_err(), "{name:?}");
        }
        for name in ["", ".", "..", "a/b"] {
            assert!(!is_plain(name));
        }
    }

    /// A folder in the top, and the same one again inside itself, with the right checks.
    #[test]
    fn a_folder_inside_itself() {
        const CONTENT: usize = 248;
        let mut data = vec![0xFF; 16 * BLOCK];
        let (mut fs, mut disk) = (Fs::new(), RamDisk::new(&mut data));
        fs.format(&mut disk).unwrap();
        let unit = &mut data[..256];
        for (n, parent) in [0, 5].into_iter().enumerate() {
            let record = [2, 1, 5, 0, parent, 0, 1, 0, 0, 0, 0, 0, b'a'];
            unit[32 + n * record.len()..][..record.len()].copy_from_slice(&record);
        }
        let mut crc = !0u32;
        let place = [1u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
        for byte in place.iter().chain(&unit[..CONTENT]) {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ ((crc & 1) * 0xEDB8_8320);
            }
        }
        unit[CONTENT..CONTENT + 4].copy_from_slice(&(!crc).to_le_bytes());
        let error = Volume::find(&data).unwrap().entries().err().unwrap();
        assert_eq!(error, "\"a\" is there twice");
    }

    #[test]
    fn no_volume() {
        for data in [vec![], vec![0xFF; 65536], b"AUFS".repeat(4096)] {
            assert!(Volume::find(&data).is_err());
        }
        let data = image("a");
        let error = Volume::find(&data[..data.len() - 1]).err().unwrap();
        assert_eq!(error, "the image ends before the volume does");
    }
}
