//! Uses volumes in RAM and in flash with the same code, and shows that nothing outside of a volume in
//! flash ever changes:
//!
//! `scripts/run.sh volume-test 180 "volume tests done"`
//!
//! `files.rs` is what a program does with storage. It runs once with a volume in RAM and once with one
//! in flash, and again after a restart: flash has everything, RAM is blank. Then the chip is reset at
//! random moments while files are written, and each file has to be whole afterwards. `measure.rs` says
//! how long things take.
//!
//! In flash it uses the 2 MiB for volumes behind Micro, and the reserved test sector, which holds how
//! far the test is. Before and after, it reads all the rest of flash and compares a checksum. It runs
//! again only after it is written again. Lite and Nano have no place for volumes in flash. There it
//! only does what works in RAM, and writes nothing.
#![no_std]
#![no_main]

mod cuts;
mod files;
mod measure;

use core::{
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_boot::{Flash, Region, RegionFlash};
use auris_chip_esp32::{
    FLASH, LAYOUT, TEST_SECTOR, VOLUMES,
    console::Console,
    flash::{FlashError, RomFlash},
    random,
    reset::{self, Reset},
    watchdog,
};
use auris_fs::{Disk, DiskError, Error, Fs, RamDisk, Volume};
use auris_kernel::*;
use auris_kernel_esp32::flash::{VolumesDisk, WindowedFlash, volumes};
use auris_runtime_esp32::println;
use auris_storage::{Key, Layout, Owner, Storage};
use cuts::{Notes, Rng, Versions};

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

const SECTOR: u32 = LAYOUT.sector_size;
/// The volume for files, from the start of the disk. Other data is directly in front of it and
/// directly behind it.
const START: u32 = 0x8_0000;
const SIZE: u32 = 0x4_0000;
/// Settings that another thread changes at the same time. Only this test has settings here.
const IN_FRONT: u32 = START - 0x1_0000;
/// How often the chip is reset at a random moment.
const RESETS: u32 = 12;

// In the test sector, which `run.sh` leaves empty. Each word is written once.
const FIRST_DONE: u32 = TEST_SECTOR.start;
/// The checksum of everything outside of the volume and this sector.
const OUTSIDE: u32 = TEST_SECTOR.start + 4;
const SECOND_DONE: u32 = TEST_SECTOR.start + 8;
const ANY_FAILED: u32 = TEST_SECTOR.start + 12;
const ALL_DONE: u32 = TEST_SECTOR.start + 16;
/// One word for each reset.
const ROUNDS: u32 = TEST_SECTOR.start + 0x40;
const SET: u32 = 0;
const EMPTY: u32 = u32::MAX;

static FAILED: AtomicU32 = AtomicU32::new(0);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

static FILES_STACK: Stack<16384> = Stack::new();
static FILES: Thread = Thread::new("files", Priority::new(5), &FILES_STACK, run);
static SETTINGS_STACK: Stack<16384> = Stack::new();
static SETTINGS: Thread = Thread::new("settings", Priority::new(5), &SETTINGS_STACK, settings);
static URGENT_STACK: Stack<2048> = Stack::new();
static URGENT: Thread = Thread::new("urgent", Priority::new(10), &URGENT_STACK, urgent);
static OTHER_STACK: Stack<2048> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(2), &OTHER_STACK, |cx| {
    measure::less_urgent(&cx)
});

fn main() -> ! {
    // Each start has this long. A hang then shows as a restart that was not planned.
    watchdog::start(100);
    static THREADS: [&Thread; 4] = [&FILES, &SETTINGS, &URGENT, &OTHER];
    start(&THREADS)
}

/// After so many milliseconds, a watchdog begins that resets the chip a second later, whatever it is
/// doing then. 0 is never.
static RESET_IN: AtomicU32 = AtomicU32::new(0);

fn urgent(cx: ThreadCx) -> ! {
    measure::more_urgent(&cx, || {
        let left = RESET_IN.load(Relaxed);
        if left > 0 {
            RESET_IN.store(left - 1, Relaxed);
            if left == 1 {
                watchdog::start(1);
            }
        }
    })
}

fn run(cx: ThreadCx) -> ! {
    let result = match VOLUMES {
        Some(region) => with_flash(&cx, region),
        None => only_ram(&cx),
    };
    if let Err(e) = result {
        println!("     stopped by {e:?}");
        check(false, "no error");
    }
    show_stack("files");
    println!(
        "volume tests done, {}",
        match FAILED.load(Relaxed) {
            0 => "all passed",
            _ => "FAILED",
        }
    );
    watchdog::stop();
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

fn show_stack(name: &str) {
    if let Some(thread) = (0..MAX_THREADS).filter_map(info).find(|t| t.name == name) {
        println!(
            "     thread {name}: {} of {} bytes of stack used",
            thread.stack_used, thread.stack_size
        );
    }
}

fn restart() -> ! {
    println!("     restarting");
    Console::flush();
    watchdog::reset()
}

type Outcome<T = ()> = Result<T, Problem>;

#[derive(Debug)]
#[allow(dead_code, reason = "they are printed")]
enum Problem {
    Files(Error),
    Flash(FlashError),
}
impl From<Error> for Problem {
    fn from(e: Error) -> Self {
        Problem::Files(e)
    }
}
impl From<DiskError> for Problem {
    fn from(e: DiskError) -> Self {
        Problem::Files(e.into())
    }
}
impl From<FlashError> for Problem {
    fn from(e: FlashError) -> Self {
        Problem::Flash(e)
    }
}

// --- What is the same for RAM and for flash ---

/// A program with a new volume.
fn first(fs: &mut Fs, volume: &mut dyn Disk, place: &str) -> Outcome {
    println!("     a new volume in {place}:");
    check(files::raw(volume)?, "erase, write and read by position");
    files::first(fs, volume, &mut check)?;
    check(files::again(fs, volume)?, "mount it again");
    Ok(())
}

/// Calls this with a volume in RAM. It lies in the middle of its memory, as the one in flash.
fn in_ram<T>(cx: &ThreadCx, work: impl FnOnce(&mut dyn Disk) -> Outcome<T>) -> Outcome<T> {
    const BLOCK: usize = RamDisk::BLOCK;
    static MEMORY: Mutex<[u8; 34 * BLOCK]> = Mutex::new([0; 34 * BLOCK]);
    let Ok(mut memory) = MEMORY.lock(cx, Deadline::NEVER) else {
        unreachable!("without a deadline, it waits");
    };
    let mut disk = RamDisk::new(&mut memory[..]);
    disk.write(0, &[0x5A; BLOCK])?;
    disk.write(33 * BLOCK as u64, &[0x5A; BLOCK])?;
    let result = work(&mut Volume::new(
        &mut disk,
        BLOCK as u64,
        32 * BLOCK as u64,
    )?)?;
    let is_same = |part: &[u8]| part.iter().all(|b| *b == 0x5A);
    let around = is_same(&memory[..BLOCK]) && is_same(&memory[33 * BLOCK..]);
    check(around, "the memory around the volume did not change");
    Ok(result)
}

fn only_ram(cx: &ThreadCx) -> Outcome {
    println!("\nvolume test, only in RAM: this layout has no place for volumes in flash");
    // SAFETY: nothing else uses flash commands, and the windows mask the interrupts.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let refused = volumes(&mut flash, || ()).err() == Some(DiskError::Outside);
    check(refused, "there is no disk in flash");
    let mut fs = Fs::new();
    if reset::reason() != Reset::Software {
        in_ram(cx, |volume| first(&mut fs, volume, "RAM"))?;
        restart()
    }
    let again = in_ram(cx, |volume| Ok(files::again(&mut fs, volume)))?;
    check(again == Err(Error::Blank), "after a restart, RAM is blank");
    Ok(())
}

// --- Flash ---

/// The disk of this thread. After each sector, less urgent threads run for a moment.
fn disk<'a>(
    flash: &'a mut WindowedFlash,
    cx: &'a ThreadCx,
) -> Result<VolumesDisk<'a, impl FnMut() + use<'a>>, DiskError> {
    volumes(flash, || {
        measure::SECTORS.fetch_add(1, Relaxed);
        cx.sleep(Duration::from_millis(1));
    })
}

fn with_flash(cx: &ThreadCx, region: Region) -> Outcome {
    // SAFETY: nothing else uses flash commands, and the windows mask the interrupts. The other
    // thread with flash has windows of its own.
    let new_flash = || WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let (mut flash, mut state) = (new_flash(), new_flash());
    let reason = reset::reason();
    if get(&mut state, ALL_DONE)? == SET {
        println!("\nvolume test ended before. Write it again to repeat it");
        return Ok(());
    }
    if get(&mut state, ANY_FAILED)? == SET {
        check(false, "the starts before passed");
    }

    let mut fs = Fs::new();
    let volume = Region::new(region.start + START, region.start + START + SIZE);
    if get(&mut state, FIRST_DONE)? != SET {
        println!("\nvolume test, first start, after {reason:?}");
        println!(
            "     the chip says that it has {:?} KiB of flash",
            flash.chip_size().map(|size| size / 1024)
        );
        // Something was in the way of an earlier try, such as a reset.
        RegionFlash::new(&mut state, TEST_SECTOR, SECTOR, || ())
            .erase_sector(TEST_SECTOR.start)
            .map_err(|_| Error::DiskFailed)?;
        first_start(cx, &mut fs, &mut flash, region, volume)?;
        let sum = checksum(&mut flash, volume)?;
        set(&mut state, OUTSIDE, sum)?;
        note_failures(&mut state)?;
        show_stack("files");
        set(&mut state, FIRST_DONE, SET)?;
        restart()
    }

    let mut round = 0;
    while round < RESETS && get(&mut state, ROUNDS + 4 * round)? == SET {
        round += 1;
    }
    {
        let mut disk = disk(&mut flash, cx)?;
        let mut volume = Volume::new(&mut disk, START.into(), SIZE.into())?;
        if get(&mut state, SECOND_DONE)? != SET {
            println!("\nvolume test, second start, after {reason:?}");
            let again = in_ram(cx, |volume| Ok(files::again(&mut fs, volume)))?;
            check(again == Err(Error::Blank), "after a restart, RAM is blank");
            let again = files::again(&mut fs, &mut volume);
            check(again == Ok(true), "after a restart, flash has everything");
            cuts::prepare(&mut fs, &mut volume)?;
        } else {
            println!("\nvolume test, after reset {round} of {RESETS}, {reason:?}");
        }
    }
    let same = checksum(&mut flash, volume)? == get(&mut state, OUTSIDE)?;
    check(same, "nothing outside of the volume has changed");

    let first_round = get(&mut state, SECOND_DONE)? != SET;
    if first_round {
        set(&mut state, SECOND_DONE, SET)?;
    }
    let mut disk = disk(&mut flash, cx)?;
    let mut volume = Volume::new(&mut disk, START.into(), SIZE.into())?;
    let start = cx.now();
    fs.mount(&mut volume)?;
    println!("     mount {} us", (cx.now() - start).as_micros());
    check(!fs.is_read_only(), "it can be mounted and written");
    let mut found = [0; 5];
    match cuts::look(&mut fs, &mut volume)? {
        Some(versions) => found = versions,
        None => check(false, "each file is whole"),
    }
    let mut notes = Kept;
    if first_round || reason == Reset::RtcWatchdog {
        let promised = first_round || notes.agree(&found);
        check(promised, "each file is whole, and as new as was promised");
    } else {
        println!("     {reason:?}: only the disk knows which versions there were");
        check(FAILED.load(Relaxed) == 0, "each file is whole");
    }
    println!("     versions {found:?}");
    notes.restart(&found);
    note_failures(&mut state)?;
    if round == RESETS {
        set(&mut state, ALL_DONE, SET)?;
        return Ok(());
    }

    set(&mut state, ROUNDS + 4 * round, SET)?;
    let random = random::weak_word();
    let delay = 1 + random % 1500;
    // Before the reset, because nobody knows when that is.
    println!(
        "     writing files, with a reset after about {} ms",
        delay + 1000
    );
    println!("     restarting");
    Console::flush();
    RESET_IN.store(delay, Relaxed);
    let mut rng = Rng(random | 1);
    match cuts::work(&mut fs, &mut volume, &mut found, &mut notes, &mut rng) {
        Err(e) => Err(e.into()),
        Ok(()) => unreachable!("it goes on until the reset"),
    }
}

fn first_start(
    cx: &ThreadCx,
    fs: &mut Fs,
    flash: &mut WindowedFlash,
    region: Region,
    volume: Region,
) -> Outcome {
    in_ram(cx, |volume| first(fs, volume, "RAM"))?;

    let start = cx.now();
    let before = checksum(flash, region)?;
    println!(
        "     checksum {before:#010x}, in {} us",
        (cx.now() - start).as_micros()
    );
    {
        let mut disk = disk(flash, cx)?;
        let size = disk.info()?.size;
        measure::all(cx, fs, &mut Volume::new(&mut disk, 0, size)?)?;
    }
    let same = checksum(flash, region)? == before;
    check(same, "nothing in front of the volumes has changed");

    let mut disk = disk(flash, cx)?;
    disk.erase(
        IN_FRONT.into(),
        (volume.start - region.start - IN_FRONT).into(),
    )?;
    let block = u64::from(SECTOR);
    let behind = u64::from(START + SIZE);
    let mut neighbour = Volume::new(&mut disk, behind, 2 * block)?;
    neighbour.erase(0, 2 * block)?;
    for at in (0..2 * block).step_by(256) {
        neighbour.write(at, &[0xA5; 256])?;
    }

    let mut volume = Volume::new(&mut disk, START.into(), SIZE.into())?;
    volume.erase(0, SIZE.into())?;
    SHARE.release(cx);
    first(
        fs,
        &mut volume,
        "flash, while another thread changes settings",
    )?;
    let settings = SHARED.acquire(cx, Deadline::NEVER).is_ok();
    check(
        settings && SETTINGS_RIGHT.load(Relaxed) == 1,
        "the settings in front of the volume are right",
    );
    Ok(())
}

static SHARE: Semaphore = Semaphore::new(0);
static SHARED: Semaphore = Semaphore::new(0);
static SETTINGS_RIGHT: AtomicU32 = AtomicU32::new(0);

/// Changes settings directly in front of the volume, with its own way to the flash.
fn settings(cx: ThreadCx) -> ! {
    if let (Ok(()), Some(region)) = (SHARE.acquire(&cx, Deadline::NEVER), VOLUMES) {
        let place = Region::new(region.start + IN_FRONT, region.start + START);
        // SAFETY: as in `with_flash`.
        let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
        let right = change_settings(&mut flash, place).unwrap_or(false);
        SETTINGS_RIGHT.store(right.into(), Relaxed);
        show_stack("settings");
        SHARED.release(&cx);
    }
    cx.exit()
}

fn change_settings(
    flash: &mut WindowedFlash,
    place: Region,
) -> Result<bool, auris_storage::Error<FlashError>> {
    const OWNER: Owner = Owner::new(1, 1);
    const KEYS: u16 = 8;
    let key = |n| Key::setting(OWNER, n + 1, 4);
    let layout = Layout::new(place, SECTOR);
    {
        let mut settings = Storage::open(flash, &layout)?;
        for n in 0..1500u32 {
            settings.set(flash, &key(n as u16 % KEYS), &n.to_le_bytes())?;
        }
    }
    let settings = Storage::open(flash, &layout)?;
    let mut right = true;
    for n in 1500 - u32::from(KEYS)..1500 {
        let mut buf = [0; 4];
        right &= settings.get(flash, &key(n as u16 % KEYS), &mut buf)? == Some(&n.to_le_bytes());
    }
    Ok(right)
}

/// A checksum of all flash that the driver reaches, except for this region and the test sector.
fn checksum(flash: &mut WindowedFlash, except: Region) -> Outcome<u32> {
    let mut sum = !0;
    let mut at = 0;
    while at < FLASH.visible {
        if let Some(skip) = [except, TEST_SECTOR].into_iter().find(|r| r.start == at) {
            at = skip.end;
            continue;
        }
        let mut words = [0; 256];
        flash.read(at, &mut words)?;
        for byte in words {
            sum ^= u32::from(byte);
            for _ in 0..8 {
                sum = sum >> 1 ^ 0xEDB8_8320 & (sum & 1).wrapping_neg();
            }
        }
        at += words.len() as u32;
    }
    Ok(!sum)
}

fn get(flash: &mut WindowedFlash, word: u32) -> Outcome<u32> {
    let mut bytes = [0; 4];
    flash.read(word, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn set(flash: &mut WindowedFlash, word: u32, value: u32) -> Outcome {
    let mut sector = RegionFlash::new(flash, TEST_SECTOR, SECTOR, || ());
    let result = sector.program(word, &value.to_le_bytes());
    Ok(result.map_err(|_| Error::DiskFailed)?)
}

fn note_failures(state: &mut WindowedFlash) -> Outcome {
    if FAILED.load(Relaxed) > 0 && get(state, ANY_FAILED)? == EMPTY {
        set(state, ANY_FAILED, SET)?;
    }
    Ok(())
}

/// What was promised before a reset, in memory that a watchdog leaves alone. Losing power clears it.
struct Kept;

#[unsafe(link_section = ".rtc_slow.volume_test")]
static mut KEPT: [Versions; 2] = [[0; 5]; 2];

impl Kept {
    fn read(&self) -> [Versions; 2] {
        // SAFETY: only the thread with the files uses it, and any content is valid.
        unsafe { (&raw const KEPT).read_volatile() }
    }

    fn write(&mut self, versions: [Versions; 2]) {
        // SAFETY: as in `read`.
        unsafe { (&raw mut KEPT).write_volatile(versions) }
    }

    /// Each file has the version of the last call that returned, or the one that was on its way.
    fn agree(&self, found: &Versions) -> bool {
        let [begun, kept] = self.read();
        let good = (0..found.len()).all(|n| found[n] == kept[n] || found[n] == begun[n]);
        if !good {
            println!("     found {found:?}, promised {kept:?}, begun {begun:?}");
        }
        good
    }

    fn restart(&mut self, found: &Versions) {
        self.write([*found; 2]);
    }
}

impl Notes for Kept {
    fn begin(&mut self, file: usize, version: u32) {
        let mut all = self.read();
        all[0][file] = version;
        self.write(all);
    }

    fn kept(&mut self, file: usize, version: u32) {
        let mut all = self.read();
        all[1][file] = version;
        self.write(all);
    }
}
