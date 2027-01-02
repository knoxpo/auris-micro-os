//! How long files take in flash, and how long flash work stops the other threads.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_fs::{Disk, Fs, Open, Result};
use auris_kernel::{Duration, ThreadCx, longest_flash_window};
use auris_runtime_esp32::println;

/// Counts the sectors that were erased or completed.
pub static SECTORS: AtomicU32 = AtomicU32::new(0);

/// The most time that a thread with a higher priority than the one with the files had to wait, and
/// one with a lower priority, in microseconds.
pub static URGENT_WAIT: AtomicU32 = AtomicU32::new(0);
pub static OTHER_WAIT: AtomicU32 = AtomicU32::new(0);

fn time<T>(cx: &ThreadCx, work: impl FnOnce() -> T) -> (T, u32, u32) {
    let (sectors, start) = (SECTORS.load(Relaxed), cx.now());
    let result = work();
    let time = (cx.now() - start).as_micros() as u32;
    (result, time, SECTORS.load(Relaxed) - sectors)
}

fn show(what: &str, times: &mut [u32]) {
    times.sort_unstable();
    println!(
        "bench {what}: typical {} us, longest {} us, of {}",
        times[times.len() / 2],
        times[times.len() - 1],
        times.len()
    );
}

/// Needs a whole disk of 2 MiB, and leaves it with files on it.
pub fn all(cx: &ThreadCx, fs: &mut Fs, disk: &mut dyn Disk) -> Result<()> {
    let blocks = disk.info()?.size / 4096;
    println!("bench a volume of {blocks} blocks of 4 KiB:");
    let (result, format, _) = time(cx, || fs.format(disk));
    result?;
    let (result, mount, _) = time(cx, || fs.mount(disk));
    result?;
    println!("bench format {format} us, mount while it is empty {mount} us");

    let mut times = [0; 300];
    for slot in &mut times {
        let (result, took, _) = time(cx, || fs.append(disk, "small", &[7; 100]));
        result?;
        *slot = took;
    }
    show("append 100 bytes", &mut times);

    // Each start adds a piece, because the last block is copied. A mount is the same as a start.
    let mut times = [0; 60];
    let (mut most, mut sectors) = (0, 0);
    for slot in &mut times {
        fs.mount(disk)?;
        let (result, took, erased) = time(cx, || fs.append(disk, "log", &[7; 5000]));
        result?;
        if took > most {
            (most, sectors) = (took, erased);
        }
        *slot = took;
    }
    show("append 5000 bytes after a mount", &mut times);
    println!(
        "bench the longest of them erased or completed {sectors} sectors, bringing pieces together"
    );
    let (result, mount, _) = time(cx, || fs.mount(disk));
    result?;
    println!("bench mount with a log in use {mount} us");
    waits(cx);

    // The largest pieces: as in `large_pieces_are_much_work` in crates/fs/tests/growth.rs.
    fs.format(disk)?;
    let part = [1; 992];
    for _ in 0..30 {
        let mut file = fs.open(disk, "large", Open::Append)?;
        for _ in 0..12 * 4 {
            fs.write(disk, &mut file, &part)?;
        }
        fs.close(disk, file)?;
        // Takes the block behind it.
        let mut file = fs.open(disk, "between", Open::Append)?;
        for _ in 0..4 {
            fs.write(disk, &mut file, &part)?;
        }
        fs.close(disk, file)?;
    }
    fs.mount(disk)?;
    let (result, took, sectors) = time(cx, || fs.append(disk, "large", &[3]));
    result?;
    println!("bench append 1 byte to 30 pieces of 48 KiB: {took} us, {sectors} sectors");
    waits(cx);
    Ok(())
}

fn waits(cx: &ThreadCx) {
    println!(
        "bench longest stop: {} us in one flash window, {} us for a more urgent thread, {} us for a less urgent one",
        longest_flash_window(cx).as_micros(),
        URGENT_WAIT.load(Relaxed),
        OTHER_WAIT.load(Relaxed)
    );
}

/// Shows how long the thread that is always ready had to wait, and that it still reads the right
/// constants from flash through the cache.
pub fn less_urgent(cx: &ThreadCx) -> ! {
    static TABLE: [u32; 1024] = {
        let mut table = [0; 1024];
        let mut n = 0;
        while n < table.len() {
            table[n] = (n as u32).wrapping_mul(0x9E37_79B1);
            n += 1;
        }
        table
    };
    let mut last = cx.now();
    loop {
        for (n, word) in core::hint::black_box(&TABLE).iter().enumerate() {
            let now = cx.now();
            OTHER_WAIT.fetch_max((now - last).as_micros() as u32, Relaxed);
            last = now;
            assert!(
                *word == (n as u32).wrapping_mul(0x9E37_79B1),
                "wrong constant"
            );
        }
    }
}

/// Wants to run each millisecond.
pub fn more_urgent(cx: &ThreadCx, mut each_time: impl FnMut()) -> ! {
    loop {
        let before = cx.now();
        cx.sleep(Duration::from_millis(1));
        let late = ((cx.now() - before).as_micros() as u32).saturating_sub(1000);
        URGENT_WAIT.fetch_max(late, Relaxed);
        each_time();
    }
}
