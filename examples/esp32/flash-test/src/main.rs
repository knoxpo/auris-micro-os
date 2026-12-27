//! Tests the flash driver, and measures how long erasing and writing take:
//!
//! `scripts/run.sh flash-test 180 "flash tests done"`
//!
//! It erases the whole slot that is not running twice, its first sectors more often, and leaves
//! it empty. In Nano there is no such slot. It uses the settings instead, and leaves out what needs
//! more than their two sectors.
#![no_std]
#![no_main]

use core::{
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_boot::{
    Flash,
    RangeError::{Misaligned, Outside},
    Region, RegionError, RegionFlash,
};
use auris_chip_esp32::{
    BOOTLOADER, FLASH, LAYOUT, SETTINGS,
    flash::{FlashError, RomFlash, running_slot},
    reset, watchdog,
};
use auris_kernel::{
    Duration, FlashWindow, Priority, Stack, Thread, ThreadCx, on_flash_window, start,
};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_runtime_esp32::println;

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

const SECTOR: u32 = LAYOUT.sector_size;
const PAGE: usize = 256;
const PAGES: usize = SECTOR as usize / PAGE;
const TWO_SLOTS: bool = LAYOUT.slot_b.is_some();
/// How many sectors there are to erase and write.
const SECTORS: usize = match TWO_SLOTS {
    true => (LAYOUT.slot_size / SECTOR) as usize,
    false => (SETTINGS.size() / SECTOR) as usize,
};

static FAILED: AtomicU32 = AtomicU32::new(0);

/// Notes and prints one result.
fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

// Room for the times of a whole slot.
static TEST_STACK: Stack<32768> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(10), &TEST_STACK, test);
static URGENT_STACK: Stack<2048> = Stack::new();
static URGENT: Thread = Thread::new("urgent", Priority::new(11), &URGENT_STACK, urgent);
static OTHER_STACK: Stack<2048> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(2), &OTHER_STACK, other);

static URGENT_RUNS: AtomicU32 = AtomicU32::new(0);
static OTHER_RUNS: AtomicU32 = AtomicU32::new(0);

fn urgent(cx: ThreadCx) -> ! {
    loop {
        URGENT_RUNS.fetch_add(1, Relaxed);
        cx.sleep(Duration::from_millis(1));
    }
}

/// Only runs when no other thread wants to.
fn other(_: ThreadCx) -> ! {
    loop {
        OTHER_RUNS.fetch_add(1, Relaxed);
    }
}

fn main() -> ! {
    // The bootloader's watchdog gives a program 9 seconds.
    watchdog::stop();
    println!("\nflash test");
    static THREADS: [&Thread; 3] = [&TEST, &URGENT, &OTHER];
    start(&THREADS)
}

fn test(cx: ThreadCx) -> ! {
    if let Some(running) = running_slot() {
        let spare = match TWO_SLOTS {
            true => LAYOUT.slot_region(running.other()),
            false => SETTINGS,
        };
        println!("slot {running:?} runs, so this uses {spare:x?}");
        // SAFETY: nothing else uses flash commands, the second core is stopped, and the windows
        // keep other threads and handlers in flash waiting.
        let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
        refusals(&mut flash, spare, LAYOUT.slot(running));
        if TWO_SLOTS {
            contents(&mut flash, spare);
            other_threads(&cx, &mut flash, spare);
        } else {
            println!("left out: borders of sectors, and other threads during an update.");
            println!("They need a second slot, and this layout has one");
        }
        times(&cx, &mut flash, spare);
    } else {
        check(false, "started from a slot");
    }
    match FAILED.load(Relaxed) {
        0 if reset::emulated() => println!("flash tests done, 1 skipped, the others passed"),
        0 => println!("flash tests done, all passed"),
        failed => println!("flash tests done, {failed} FAILED"),
    }
    cx.exit()
}

/// Writes only ones where it must not write. They change nothing, even if a check is broken.
fn refusals(flash: &mut WindowedFlash, spare: Region, running: u32) {
    let ones = [0xFF; 8];
    let mut bytes = [0; 8];

    let mut view = RegionFlash::new(flash, spare, SECTOR, || ());
    let mut refused = true;
    for offset in [
        BOOTLOADER.start,
        LAYOUT.slot_b.map_or(BOOTLOADER.end - 4, |b| b.selection[0]),
        running,
        spare.start - 4,
        spare.end - 4,
        spare.end,
        u32::MAX - 3,
    ] {
        let outside = Err(RegionError::Refused(Outside));
        refused &= view.program(offset, &ones) == outside;
        refused &= view.read(offset, &mut bytes) == outside;
    }
    check(refused, "a region refuses the rest of flash");

    // SAFETY: only asks for the size.
    let size = unsafe { RomFlash::new() }.size();
    println!("the flash chip has {} KiB", size / 1024);
    let outside = Err(FlashError::Refused(Outside));
    // The bootloader has set it, so that nothing behind the profile can be reached.
    let mut refused = size == FLASH.visible;
    for offset in [size - 4, size, u32::MAX - 3] {
        refused &= flash.program(offset, &ones) == outside;
        refused &= flash.read(offset, &mut bytes) == outside;
    }
    refused &= flash.erase_sector(size) == outside;
    // Only the second page is outside. The first must not be read either.
    let mut pages = [0x5A; 2 * PAGE];
    refused &= flash.read(size - PAGE as u32, &mut pages) == outside && pages == [0x5A; 2 * PAGE];
    check(refused, "the driver refuses what is not in the chip");

    let misaligned = Err(FlashError::Refused(Misaligned));
    let at = spare.start;
    let refused = flash.program(at + 2, &ones) == misaligned
        && flash.program(at, &ones[..7]) == misaligned
        && flash.read(at + 1, &mut bytes) == misaligned
        && flash.read(at, &mut bytes[..5]) == misaligned
        && flash.erase_sector(at + 0x100) == misaligned;
    check(refused, "the driver refuses what is not aligned");
}

/// Different in every page, so that data in a wrong place is noticed.
fn pattern(page: usize) -> [u8; PAGE] {
    core::array::from_fn(|n| (n * 7 + page * 13 + page / 256) as u8)
}

fn holds(flash: &mut impl Flash, offset: u32, wanted: &[u8; PAGE]) -> bool {
    let mut bytes = [0; PAGE];
    flash.read(offset, &mut bytes).is_ok() && bytes == *wanted
}

fn page_at(start: u32, page: usize) -> u32 {
    start + (page * PAGE) as u32
}

fn contents(flash: &mut WindowedFlash, spare: Region) {
    let mut view = RegionFlash::new(flash, spare, SECTOR, || ());
    let mut right = true;
    for sector in 0..3 {
        right &= view.erase_sector(spare.start + sector * SECTOR).is_ok();
    }
    for page in 0..3 * PAGES {
        let at = page_at(spare.start, page);
        right &= holds(&mut view, at, &[0xFF; PAGE]);
        right &= view.program(at, &pattern(page)).is_ok();
    }
    for page in 0..3 * PAGES {
        right &= holds(&mut view, page_at(spare.start, page), &pattern(page));
    }
    check(right, "erase, write and read back");

    let mut right = view.erase_sector(spare.start + SECTOR).is_ok();
    for page in 0..3 * PAGES {
        let wanted = if page / PAGES == 1 {
            [0xFF; PAGE]
        } else {
            pattern(page)
        };
        right &= holds(&mut view, page_at(spare.start, page), &wanted);
    }
    check(right, "an erase leaves the sectors around it alone");

    // Across the border of a page and of a sector, from an address that starts neither.
    let at = spare.start + 2 * SECTOR - 20;
    let right = view.erase_sector(spare.start + 2 * SECTOR).is_ok()
        && view.program(at, &pattern(5)).is_ok()
        && holds(&mut view, at, &pattern(5));
    check(right, "write across the border of two sectors");

    let twice = view.program(spare.start, &[0xFF; 4]);
    check(
        twice == Err(RegionError::NotKept),
        "writing without an erase is noticed",
    );
}

fn other_threads(cx: &ThreadCx, flash: &mut WindowedFlash, spare: Region) {
    let runs = || (URGENT_RUNS.load(Relaxed), OTHER_RUNS.load(Relaxed));
    let mut view = RegionFlash::new(flash, spare, SECTOR, || cx.sleep(Duration::from_millis(5)));
    let mut right = true;
    for sector in 0..8 {
        let offset = spare.start + sector * SECTOR;
        let before = runs();
        right &= view.erase_sector(offset).is_ok();
        let between = runs();
        right &= view.program(offset, &[0x5A; SECTOR as usize]).is_ok();
        let after = runs();
        right &= before.0 < between.0 && between.0 < after.0;
        right &= before.1 < between.1 && between.1 < after.1;
    }
    check(right, "all threads run between two sectors");
}

/// How long the last flash window was, in microseconds. This is how long threads stand still.
static LAST: AtomicU32 = AtomicU32::new(0);

/// Writes and erases every sector of `spare` once.
fn times(cx: &ThreadCx, flash: &mut WindowedFlash, spare: Region) {
    let mut erases = [0; SECTORS];
    let mut writes = [0; SECTORS * PAGES];
    let mut right = true;
    on_flash_window(
        cx,
        Some(|window| {
            if let FlashWindow::Closed(time) = window {
                LAST.store(time.as_micros() as u32, Relaxed);
            }
        }),
    );
    for (sector, erase) in erases.iter_mut().enumerate() {
        let offset = spare.start + sector as u32 * SECTOR;
        right &= flash.erase_sector(offset).is_ok();
        let first = sector * PAGES;
        for page in first..first + PAGES {
            let data = pattern(page);
            // One page is one window.
            right &= flash.program(page_at(spare.start, page), &data).is_ok();
            writes[page] = LAST.load(Relaxed);
        }
        for page in first..first + PAGES {
            right &= holds(flash, page_at(spare.start, page), &pattern(page));
        }
        // Timed with a full sector, because an empty one may be quicker.
        right &= flash.erase_sector(offset).is_ok();
        *erase = LAST.load(Relaxed);
        for page in first..first + PAGES {
            right &= holds(flash, page_at(spare.start, page), &[0xFF; PAGE]);
        }
    }
    on_flash_window(cx, None);
    check(right, "every sector keeps data and erases");

    let shortest = show("erase 4 KiB", &mut erases);
    show("program 256 bytes", &mut writes);
    let name = "the times are those of real flash";
    if reset::emulated() {
        println!("skip {name}: the emulator writes and erases at once");
    } else {
        check(shortest > 1_000, name);
    }
}

/// Prints the times and returns the shortest.
fn show(name: &str, times: &mut [u32]) -> u32 {
    times.sort_unstable();
    let (shortest, longest) = (times[0], times[times.len() - 1]);
    println!(
        "bench {name}: shortest {shortest} us, typical {} us, longest {longest} us, of {}",
        times[times.len() / 2],
        times.len()
    );
    shortest
}
