//! What a program does with storage. It gets a disk, and does not know whether that is in RAM or in
//! flash. Nothing in this file names either of them.

use auris_fs::{Disk, DiskError, Error, Fs, Open, Result};

/// How often the file `log` gets [`PART`] more bytes.
const PARTS: usize = 40;
const PART: usize = 100;

/// Uses files on a new disk, and leaves some behind.
pub fn first(fs: &mut Fs, disk: &mut dyn Disk, check: &mut dyn FnMut(bool, &str)) -> Result<()> {
    check(fs.mount(disk) == Err(Error::Blank), "a new disk is blank");
    fs.format(disk)?;
    fs.mount(disk)?;
    let room = fs.space();

    fs.put(disk, "hello.txt", b"hello")?;
    check(holds(fs, disk, "hello.txt", b"hello")?, "write and read");
    fs.append(disk, "hello.txt", b" again")?;
    check(
        holds(fs, disk, "hello.txt", b"hello again")?,
        "add to the end",
    );

    fs.create_dir(disk, "docs")?;
    fs.copy(disk, "hello.txt", None, "docs/copy.txt")?;
    check(
        holds(fs, disk, "docs/copy.txt", b"hello again")?
            && holds(fs, disk, "hello.txt", b"hello again")?,
        "copy into a folder",
    );
    check(
        fs.remove(disk, "docs") == Err(Error::NotEmpty),
        "a folder with a file stays",
    );
    fs.put(disk, "new", b"newer")?;
    fs.rename(disk, "new", "hello.txt")?;
    check(
        holds(fs, disk, "hello.txt", b"newer")? && fs.size(disk, "new") == Err(Error::NotFound),
        "rename over another file",
    );

    for n in 0..PARTS {
        fs.append(disk, "log", &[n as u8; PART])?;
    }
    check(log_is_whole(fs, disk)?, "a file grows");
    fs.copy(disk, "log", None, "docs/log")?;
    let less = fs.space();
    fs.remove(disk, "docs/log")?;
    check(
        less < room && fs.space() > less && fs.size(disk, "docs/log") == Err(Error::NotFound),
        "removing a file gives its room back",
    );
    fs.put(disk, "gone", b"1")?;
    fs.remove(disk, "gone")?;

    let mut names = 0;
    let mut list = fs.list(disk, "")?;
    while let Some(entry) = fs.next_entry(disk, &mut list)? {
        names += match (entry.name(), entry.is_folder, entry.size as usize) {
            (Some("hello.txt"), false, 5) | (Some("docs"), true, 0) => 1,
            (Some("log"), false, size) if size == PARTS * PART => 1,
            _ => 100,
        };
    }
    check(names == 3, "list the files");
    Ok(())
}

/// Starts to use the disk again, and says whether all that [`first`] left is there.
pub fn again(fs: &mut Fs, disk: &mut dyn Disk) -> Result<bool> {
    fs.mount(disk)?;
    Ok(holds(fs, disk, "hello.txt", b"newer")?
        && holds(fs, disk, "docs/copy.txt", b"hello again")?
        && fs.size(disk, "gone") == Err(Error::NotFound)
        && log_is_whole(fs, disk)?)
}

/// Uses a disk by position, without files. Needs two blocks, and leaves them empty.
pub fn raw(disk: &mut dyn Disk) -> Result<bool, DiskError> {
    let info = disk.info()?;
    let block = u64::from(info.erase_unit);
    disk.erase(0, 2 * block)?;
    // Across the border of the two.
    disk.write(block - 4, b"raw DATA")?;
    disk.sync()?;
    let mut back = [0; 12];
    disk.read(block - 8, &mut back)?;
    let mut right = back == *b"\xFF\xFF\xFF\xFFraw DATA";
    // Turning a 0 into a 1 takes an erase.
    right &= disk.write(block, b"data") == Err(DiskError::NotKept);

    let outside = Err(DiskError::Outside);
    for at in [info.size - 4, info.size, u64::MAX - 7, (1 << 32) - 8] {
        right &= disk.write(at, &[0xFF; 8]) == outside && disk.read(at, &mut back[..8]) == outside;
    }
    right &= disk.erase(info.size, block) == outside && disk.erase(0, info.size + block) == outside;
    let misaligned = Err(DiskError::Misaligned);
    right &= disk.write(2, b"DATA") == misaligned && disk.read(0, &mut back[..3]) == misaligned;
    right &= disk.erase(4, block) == misaligned && disk.erase(0, 4) == misaligned;
    disk.erase(0, 2 * block)?;
    Ok(right)
}

fn holds(fs: &mut Fs, disk: &mut dyn Disk, path: &str, wanted: &[u8]) -> Result<bool> {
    let mut buf = [0; 32];
    let length = fs.get(disk, path, &mut buf)?;
    Ok(buf.get(..length) == Some(wanted))
}

fn log_is_whole(fs: &mut Fs, disk: &mut dyn Disk) -> Result<bool> {
    let mut file = fs.open(disk, "log", Open::Read)?;
    let mut right = true;
    for n in 0..PARTS {
        let mut part = [0; PART];
        let length = fs.read(disk, &mut file, &mut part)?;
        right &= length == PART && part == [n as u8; PART];
    }
    right &= fs.read(disk, &mut file, &mut [0; 1])? == 0;
    fs.close(disk, file)?;
    Ok(right)
}
