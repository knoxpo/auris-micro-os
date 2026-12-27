//! Holds the calls of the file system, so that `scripts/fs_size.sh` can see how large they are.
//! The features choose the calls. It uses none of them: the calls themselves would count too.
#![no_std]
#![no_main]

#[cfg(feature = "read")]
use core::sync::atomic::AtomicU8;

use auris::{Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static SIZE: Thread = Thread::new("size", Priority::new(5), &STACK, size);

auris::app!(SIZE);

#[cfg(feature = "read")]
static FS_STATE: [AtomicU8; size_of::<auris_fs::Fs>()] = [const { AtomicU8::new(0) }; _];
#[cfg(feature = "read")]
static FS_FILE: [AtomicU8; size_of::<auris_fs::File>()] = [const { AtomicU8::new(0) }; _];

/// Keeps these functions in the program.
macro_rules! keep {
    ($($call:path),* $(,)?) => {
        [$(core::hint::black_box($call as *const ())),*].len()
    };
}

/// Files need no more than this from a disk. Through `dyn`, all of its calls stay.
#[cfg(feature = "disks")]
type Use = fn(&mut dyn auris_fs::Disk);

#[cfg(feature = "disks")]
fn in_ram(memory: &mut [u8], start: u64, size: u64, call: Use) -> Result<(), auris_fs::DiskError> {
    call(&mut auris_fs::Volume::new(
        auris_fs::RamDisk::new(memory),
        start,
        size,
    )?);
    Ok(())
}

#[cfg(feature = "disks")]
fn in_flash(cx: &ThreadCx, start: u64, size: u64, call: Use) -> Result<(), auris_fs::DiskError> {
    use auris_kernel_esp32::flash::{WindowedFlash, volumes};
    // SAFETY: nothing else uses flash commands. It is never called.
    let flash = unsafe { auris_chip_esp32::flash::RomFlash::new() };
    let mut flash = WindowedFlash::new(cx, flash);
    let disk = volumes(&mut flash, || cx.sleep(auris::Duration::from_millis(1)))?;
    call(&mut auris_fs::Volume::new(disk, start, size)?);
    Ok(())
}

fn size(cx: ThreadCx) -> ! {
    #[allow(unused_mut, reason = "without any group, nothing is added")]
    let mut calls = 0;
    #[cfg(feature = "read")]
    {
        use auris_fs::Fs;
        calls += keep!(
            Fs::mount_read_only,
            Fs::open,
            Fs::read,
            Fs::seek,
            Fs::discard,
            Fs::get
        );
        // Their sizes show how much RAM a volume and an open file take.
        core::hint::black_box((&FS_STATE, &FS_FILE));
    }
    #[cfg(feature = "write")]
    {
        use auris_fs::Fs;
        calls += keep!(Fs::mount, Fs::format, Fs::write, Fs::sync, Fs::close);
        calls += keep!(Fs::put, Fs::append);
    }
    #[cfg(feature = "folders")]
    {
        use auris_fs::Fs;
        calls += keep!(Fs::create_dir, Fs::remove, Fs::list, Fs::next_entry);
        calls += keep!(Fs::size, Fs::space);
    }
    #[cfg(feature = "copy")]
    {
        calls += keep!(auris_fs::Fs::copy, auris_fs::Fs::rename);
    }
    #[cfg(feature = "disks")]
    {
        calls += keep!(in_ram, in_flash);
    }
    println!("fs-size: {calls} calls");
    loop {
        cx.sleep(auris::Duration::from_millis(1000));
    }
}
