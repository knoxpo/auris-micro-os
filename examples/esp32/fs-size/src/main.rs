//! Uses the file system on a volume in RAM, so that `scripts/fs_size.sh` can see how large it
//! is. The features choose the calls.
#![no_std]
#![no_main]

use core::hint::black_box;

use auris::{Priority, Stack, Thread, ThreadCx, println};
use auris_fs::{Disk, RamDisk};

static STACK: Stack<8192> = Stack::new();
static FILES: Thread = Thread::new("files", Priority::new(5), &STACK, files);

auris::app!(FILES);

fn files(_: ThreadCx) -> ! {
    let mut memory = [0xFF; 4096];
    let mut ram = RamDisk::new(&mut memory);
    // The compiler must not know which disk this is, because a real program can have two.
    let disk: &mut dyn Disk = black_box(&mut ram);
    let mut ok = disk.erase(0, 512).is_ok() & disk.write(0, &[0; 4]).is_ok();
    ok &= disk.read(0, &mut [0; 4]).is_ok() & disk.info().is_ok() & disk.sync().is_ok();
    #[cfg(feature = "read")]
    {
        ok &= calls(disk).is_ok();
    }
    println!("fs-size: {}", if ok { "ok" } else { "failed" });
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(feature = "read")]
fn calls(disk: &mut dyn Disk) -> auris_fs::Result<()> {
    use auris_fs::{Fs, Open};
    let mut buf = [0; 16];
    let mut volume = Fs::new();
    let fs = black_box(&mut volume);
    #[cfg(feature = "write")]
    {
        fs.format(disk)?;
        fs.put(disk, black_box("a.txt"), b"hello")?;
        fs.append(disk, black_box("a.txt"), b" again")?;
        let mut file = fs.open(disk, black_box("a.txt"), black_box(Open::Append))?;
        fs.write(disk, &mut file, b"!")?;
        fs.sync(disk, &mut file)?;
        fs.close(disk, file)?;
    }
    fs.mount(disk)?;
    fs.get(disk, black_box("a.txt"), &mut buf)?;
    let mut file = fs.open(disk, black_box("a.txt"), Open::Read)?;
    fs.seek(&mut file, 1)?;
    fs.read(disk, &mut file, &mut buf)?;
    fs.close(disk, file)?;
    #[cfg(feature = "folders")]
    {
        fs.create_dir(disk, black_box("docs"))?;
        let mut list = fs.list(disk, black_box(""))?;
        while let Some(entry) = fs.next_entry(disk, &mut list)? {
            black_box(entry.name_bytes());
        }
        fs.remove(disk, black_box("docs"))?;
        black_box(fs.size(disk, black_box("a.txt"))?);
        black_box(fs.space());
    }
    #[cfg(feature = "copy")]
    {
        let mut second = Fs::new();
        let other = black_box(&mut second);
        fs.copy(disk, black_box("a.txt"), None, black_box("b.txt"))?;
        fs.rename(disk, black_box("b.txt"), black_box("c.txt"))?;
        let mut memory = [0xFF; 4096];
        let mut ram = RamDisk::new(&mut memory);
        let to: &mut dyn Disk = black_box(&mut ram);
        other.format(to)?;
        fs.copy(disk, black_box("c.txt"), Some((other, to)), black_box("d.txt"))?;
    }
    Ok(())
}
