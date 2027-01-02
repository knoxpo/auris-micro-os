//! Deep sleep: by time, by a pin, what survives it, and what keeps the device awake.
//!
//! `scripts/sleep_test.sh` runs it, and checks the times with the clock of the computer. In the emulator,
//! a restart takes the place of sleep.
//!
//! Each start of the program does one step. After the tests it sleeps on and on, and wakes every 5
//! seconds. It writes to the one sector of flash that is there for tests.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Duration, ThreadCx, println,
    sleep::{self, Kept, StaysAwake, Wake},
};
use auris_boot::Flash;
use auris_chip_esp32::{
    LAYOUT, TEST_SECTOR,
    console::Console,
    cpu,
    flash::{RomFlash, running_slot},
    pin::{Pin, Pull},
    reset, sleep as chip, timer, watchdog,
};
use auris_kernel_esp32::flash::{WindowedFlash, is_writing};

auris::board!();

#[derive(Clone, Copy, Debug, PartialEq, Kept)]
struct Progress {
    step: u8,
    failed: bool,
    /// Where the slow clock was when it was asked to sleep.
    ticks: u64,
    wake_ups: u32,
    /// The number of the last crash record.
    crash: u32,
}

#[auris::kept]
static PROGRESS: Kept<Progress> = Kept::new();
#[auris::kept]
static LARGE: Kept<[u32; 256]> = Kept::new();

/// Without the tests, for a version on trial and for an update.
const PLAIN: bool = cfg!(any(
    feature = "plain",
    feature = "update",
    feature = "damaged"
));
const PRETENDED: bool = cfg!(feature = "pretended-sleep");
/// GPIO4 and GPIO25 of the board file.
const BUTTON: Pin = Pin::new(4).unwrap();
const STAYS: Pin = Pin::new(25).unwrap();
/// GPIO32, the other button.
const OTHER: Pin = Pin::new(32).unwrap();
/// The levels of these two, and the pins that wake the chip when they are high, and when they are low. In each, the
/// first pin wakes it, and the second does not. The last one takes both ways of the chip to wake by a low pin.
const BY_PINS: [(Pull, Pull, u64, u64); 3] = [
    (Pull::Up, Pull::Down, 1 << 4 | 1 << 32, 0),
    (Pull::Down, Pull::Up, 0, 1 << 4),
    (Pull::Down, Pull::Up, 0, 1 << 4 | 1 << 32),
];
/// Bytes that only make the program almost as large as Micro allows, because the bootloader reads all of it after each wake-up.
#[cfg(feature = "large")]
#[used]
static FILLING: [u8; 650_000] = [0x5A; 650_000];
/// Of the slow clock, about. The computer measures it better.
const TICKS_PER_SECOND: u64 = 150_000;

fn large(seed: u32) -> [u32; 256] {
    core::array::from_fn(|i| (i as u32 + seed).wrapping_mul(0x9E37_79B9))
}

/// Its number, or 0.
fn last_crash(cx: &ThreadCx) -> u32 {
    auris::crash_record(cx, 0).map_or(0, |record| record.sequence)
}

struct Test<'a> {
    cx: &'a ThreadCx,
    progress: Progress,
    /// The slow clock when the program began.
    began: u64,
}

impl Test<'_> {
    fn check(&mut self, passed: bool, name: &str) {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        self.progress.failed |= !passed;
    }

    /// Keeps the progress for the next start. Whatever comes after this is part of the next step.
    fn next_step(&mut self) {
        self.progress.step += 1;
        self.progress.ticks = chip::ticks();
        PROGRESS.set(self.cx, &self.progress);
    }

    /// Tries it until it works. Comes back only if something keeps the device awake for a minute.
    fn sleeps(&mut self) {
        self.next_step();
        println!("     restarting");
        let mut last = None;
        for _ in 0..60 {
            let Err(why) = sleep::now(self.cx);
            if last != Some(why) {
                println!("     still awake: {why:?}");
                last = Some(why);
            }
            self.cx.sleep(Duration::from_millis(1000));
        }
        self.check(false, "sleeps within a minute");
    }

    /// About how long it slept, with its work before.
    fn slept(&mut self, least_ms: u64, most_ms: u64) {
        let ticks = chip::ticks() - self.progress.ticks;
        // What the start of the program itself took so far is in it too.
        let ms = ticks * 1000 / TICKS_PER_SECOND;
        println!("     {ms} ms by the slow clock, if it has 150 kHz");
        self.check(
            (least_ms..=most_ms).contains(&ms),
            "slept for about that long",
        );
    }

    fn step(&mut self, board: &mut board::Board) {
        let woken = sleep::woken();
        match self.progress.step {
            0 => {
                self.check(woken.is_none(), "power on is no wake-up");
                self.check(LARGE.get(self.cx).is_none(), "nothing is kept at first");
                self.refusals(board);
                self.progress.crash = last_crash(self.cx);
                LARGE.set(self.cx, &large(1));
                board.stays.set(true);
                board.goes_off.set(true);
                sleep::wake_in(Duration::from_millis(1000));
                self.sleeps();
            }
            1 => {
                self.check(woken == Some(Wake::Time), "the time woke it");
                self.slept(900, 4000);
                self.check(LARGE.get(self.cx) == Some(large(1)), "1024 bytes survive");
                let same = last_crash(self.cx) == self.progress.crash;
                self.check(same, "a wake-up is no crash");
                self.check(sleep::missed() == 0, "no step was missed");
                // wake_in was only for that sleep. Now two steps of 5 seconds pass while it is awake.
                self.cx.sleep(Duration::from_millis(10_500));
                self.sleeps();
            }
            2 => {
                self.check(woken == Some(Wake::Time), "the time woke it again");
                self.check(sleep::missed() == 2, "two steps were missed and counted");
                self.next_step();
                println!("     restarting");
                Console::flush();
                watchdog::reset()
            }
            3 => {
                self.check(woken.is_none(), "a restart is no wake-up");
                self.check(
                    LARGE.get(self.cx) == Some(large(1)),
                    "a restart leaves the data",
                );
                LARGE.set(self.cx, &large(2));
                self.check(
                    LARGE.get(self.cx) == Some(large(2)),
                    "new data takes its place",
                );
                self.by_pin(0);
            }
            4..=6 if !PRETENDED => {
                let named = matches!(woken, Some(Wake::Buttons(which))
                    if which.has(&board.button) && !which.has(&board.other_button));
                println!("     {woken:?}");
                self.check(named, "the pin woke it, and has its name");
                self.slept(0, 3000);
                match self.progress.step {
                    6 => self.by_time(),
                    step => self.by_pin(usize::from(step) - 3),
                }
            }
            4 | 7 => {
                if !PRETENDED {
                    self.check(woken == Some(Wake::Time), "the alarm woke it");
                    let ticks = self.began.saturating_sub(self.progress.ticks);
                    let cycles = chip::count(1024).expect("the slow clock runs");
                    let us = ticks * u64::from(cycles) / 1024 / u64::from(chip::CRYSTAL_MHZ);
                    println!("     the program began {us} us after the alarm");
                }
                println!(
                    "sleep tests done, {}",
                    if self.progress.failed {
                        "FAILED"
                    } else {
                        "all passed"
                    }
                );
                self.sleeps();
            }
            _ => {
                self.progress.step = 8;
                self.progress.wake_ups += 1;
                if PLAIN && self.progress.wake_ups == 1 {
                    LARGE.set(self.cx, &large(2));
                }
                let kept = LARGE.get(self.cx) == Some(large(2));
                println!(
                    "wake-up {}, by {woken:?}, {} missed, the data is {}, {} us after the start, slow clock {}",
                    self.progress.wake_ups,
                    sleep::missed(),
                    if kept { "right" } else { "WRONG" },
                    timer::now(),
                    chip::ticks()
                );
                if cfg!(feature = "damaged") && self.progress.wake_ups == 2 {
                    damage(self.cx);
                }
                self.sleeps();
            }
        }
    }

    /// Everything here has to come back at once, and leave the device as it was.
    fn refusals(&mut self, board: &board::Board) {
        // The script looks for the warning. No other part of deep sleep would say that somebody forgot this one.
        let forgotten = sleep::stay_awake("forgotten", Duration::from_millis(10));
        self.cx.sleep(Duration::from_millis(20));
        let refused = [sleep::now(self.cx), sleep::now(self.cx)].map(|r| r.unwrap_err());
        self.check(
            refused == [StaysAwake::Lock("forgotten"); 2],
            "a wake lock keeps it awake, also after its time",
        );
        drop(forgotten);

        WRITE.store(1, Relaxed);
        let mut waited = 0;
        while !is_writing() && waited < 5000 {
            self.cx.sleep(Duration::from_millis(1));
            waited += 1;
        }
        // The writer is less urgent, so it stands still in the middle of its work.
        self.check(is_writing(), "another thread writes to flash");
        if is_writing() {
            let refused = [sleep::now(self.cx), sleep::off(self.cx)];
            let flash = refused.map(|r| r.unwrap_err()) == [StaysAwake::Flash; 2];
            self.check(flash, "no sleep and no off in the middle of a write");
        }
        WRITE.store(0, Relaxed);
        while DONE.load(Relaxed) == 0 {
            self.cx.sleep(Duration::from_millis(1));
        }

        BUTTON.set_pull(Pull::Up);
        self.cx.sleep(Duration::from_millis(5));
        if BUTTON.read() {
            let Err(why) = sleep::now(self.cx);
            let named = matches!(why, StaysAwake::Pressed(which)
                if which.has(&board.button) && !which.has(&board.other_button));
            println!("     {why:?}");
            self.check(named, "a pressed button keeps it awake, and has its name");
        } else {
            println!("skip a pressed button: this chip has no resistors inside");
        }
        BUTTON.set_pull(Pull::Down);
        self.cx.sleep(Duration::from_millis(5));
    }

    /// A pin that already has the level that wakes the chip. `sleep::now` refuses that, so this goes around
    /// it.
    fn by_pin(&mut self, case: usize) {
        if PRETENDED {
            println!("skip waking up by a pin: a restart takes the place of sleep");
            sleep::wake_in(Duration::from_millis(100));
            return self.sleeps();
        }
        self.next_step();
        println!("     restarting");
        Console::flush();
        let (button, other, high, low) = BY_PINS[case];
        BUTTON.set_pull(button);
        OTHER.set_pull(other);
        self.cx.sleep(Duration::from_millis(5));
        let sleep = chip::Sleep {
            slot: running_slot().expect("this program runs from a slot"),
            // If the pin does not do it.
            alarm: Some(chip::ticks() + 5 * TICKS_PER_SECOND),
            ways: chip::Ways::new(high, low).expect("the chip can wake by these"),
            keep: 0,
        };
        // SAFETY: interrupts are masked, the writer has ended, and this program has no radio.
        cpu::masked(|| unsafe { chip::enter(sleep) })
    }

    /// With an alarm that this program knows, so that the next start can tell how long it took to come back.
    fn by_time(&mut self) {
        println!("     restarting");
        Console::flush();
        let alarm = chip::ticks() + TICKS_PER_SECOND;
        self.progress.step += 1;
        self.progress.ticks = alarm;
        PROGRESS.set(self.cx, &self.progress);
        let sleep = chip::Sleep {
            slot: running_slot().expect("this program runs from a slot"),
            alarm: Some(alarm),
            ways: chip::Ways::default(),
            keep: 0,
        };
        // SAFETY: as in `by_pin`.
        cpu::masked(|| unsafe { chip::enter(sleep) })
    }
}

/// Nothing but the reset line or the power brings it back, also not `wake_every`.
fn off(cx: &ThreadCx) -> ! {
    let _board = board::Board::take().expect("only this thread takes the board");
    println!(
        "     start for off, {:?}, by {:?}, something is kept: {}",
        reset::reason(),
        sleep::woken(),
        LARGE.get(cx).is_some()
    );
    LARGE.set(cx, &large(1));
    println!("     off now");
    loop {
        let Err(why) = sleep::off(cx);
        println!("FAIL still awake: {why:?}");
        cx.sleep(Duration::from_millis(1000));
    }
}

/// `sleep::off` right after a wake-up, before the board is taken, with GPIO25 still held high. Without a board file
/// nobody knows that pin, and all the same it must not stay on for good. This only sets the pins and does not switch
/// the device off, because nothing would bring it back.
fn off_lets_go() -> bool {
    STAYS.input(Pull::Down);
    let is_held = STAYS.read();
    let off = chip::Sleep {
        slot: running_slot().expect("this program runs from a slot"),
        alarm: None,
        ways: chip::Ways::default(),
        keep: 0,
    };
    // SAFETY: interrupts are masked. Only the board module sets pins, and that does it anew.
    cpu::masked(|| unsafe { chip::set_outputs(&off) });
    let start = timer::now();
    while timer::now() - start < 100 {}
    println!(
        "     GPIO25 was held: {is_held}, and is high now: {}",
        STAYS.read()
    );
    is_held && !STAYS.read()
}

/// Changes 4 bytes of the signature behind the program, and gives the whole a checksum that fits, as somebody could
/// who can write flash. So nothing but the signature is wrong.
#[cfg(feature = "damaged-signature")]
fn damage(cx: &ThreadCx) {
    println!(
        "{} the signature is damaged now",
        if damage_signature(cx).is_some() {
            "pass"
        } else {
            "FAIL"
        }
    );
}

#[cfg(feature = "damaged-signature")]
fn damage_signature(cx: &ThreadCx) -> Option<()> {
    use auris_boot::{IMAGE_RECORD_LEN, ImageRecord, SIGNATURE_LEN, hash_flash};
    use sha2::{Digest, Sha256};
    /// Where the number that the key made begins in the signature.
    const MADE: u32 = 812;
    let slot = running_slot()?;
    let (start, place) = (LAYOUT.slot(slot), LAYOUT.image_record(slot));
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let mut record = [0; IMAGE_RECORD_LEN];
    flash.read(place, &mut record).ok()?;
    let mut record = ImageRecord::from_bytes(&record)?;
    let signature = start + record.length - SIGNATURE_LEN as u32;
    let mut first = [0; 4];
    flash.read(signature, &mut first).ok()?;
    if first[..2] != [0xE7, 2] {
        return None;
    }
    flash.program(signature + MADE, &[0; 4]).ok()?;
    let mut hash = Sha256::new();
    hash_flash(&mut flash, start, record.length, &mut hash).ok()?;
    record.sha256 = hash.finalize().into();
    flash.erase_sector(place).ok()?;
    flash.program(place, &record.to_bytes()).ok()
}

/// Changes 4 bytes of the program in flash, that nothing uses.
#[cfg(not(feature = "damaged-signature"))]
fn damage(cx: &ThreadCx) {
    static UNUSED: [u8; 8] = *b"unused!!";
    /// The constants begin here, with the first byte of the slot.
    const CONSTANTS: usize = 0x3F40_0000;
    let slot = running_slot().expect("this program runs from a slot");
    let address = core::hint::black_box(&UNUSED).as_ptr().addr();
    let at = (LAYOUT.slot(slot) + (address - CONSTANTS) as u32).next_multiple_of(4);
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let mut found = [0; 4];
    let there = flash.read(at, &mut found).is_ok() && UNUSED.windows(4).any(|w| w == found);
    let done = there && flash.program(at, &[0; 4]).is_ok();
    println!(
        "{} the program is damaged now",
        if done { "pass" } else { "FAIL" }
    );
}

/// 1 while `writer` should write.
static WRITE: AtomicU32 = AtomicU32::new(0);
static DONE: AtomicU32 = AtomicU32::new(0);

/// Writes the same again and again, so that nothing changes after the first time.
#[auris::thread(priority = 2, stack = 4096)]
fn writer(cx: ThreadCx) -> ! {
    while WRITE.load(Relaxed) == 0 {
        cx.sleep(Duration::from_millis(1));
    }
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    while WRITE.load(Relaxed) == 1 {
        let data = [0; 1024];
        if let Err(e) = flash.program(TEST_SECTOR.start, &data) {
            println!("FAIL the writer stopped: {e:?}");
            break;
        }
    }
    DONE.store(1, Relaxed);
    cx.exit()
}

#[cfg(feature = "update")]
#[auris::thread(priority = 3, stack = auris::update::STACK)]
fn updates(cx: ThreadCx) -> ! {
    use auris::update::{Epoch, Product, over_cable};
    /// Nobody has a key for it, so it takes no update. It answers that it could.
    const PRODUCT: Product = Product {
        name: "sleep-test",
        board_revision: 1,
        epoch: Epoch::new(1),
        keys: &[],
    };
    over_cable(cx, &PRODUCT, || Ok(()))
}

#[cfg_attr(
    feature = "update",
    auris::main(priority = 5, stack = 12288, threads = [writer, updates])
)]
#[cfg_attr(
    not(feature = "update"),
    auris::main(priority = 5, stack = 12288, threads = [writer])
)]
fn test(cx: ThreadCx) -> ! {
    let began = chip::ticks();
    if cfg!(feature = "off") {
        off(&cx);
    }
    let progress = PROGRESS.get(&cx);
    // Held since the sleep, until the board is taken.
    let stayed = STAYS.read();
    if progress.is_none() && !PLAIN {
        let nothing = matches!(sleep::now(&cx), Err(StaysAwake::NoWakeUp));
        println!(
            "{} without anything that wakes it, it does not sleep",
            if nothing { "pass" } else { "FAIL" }
        );
    }
    if progress.is_some_and(|progress| progress.step == 1) {
        if PRETENDED {
            println!("skip the pins of off: the emulator holds none");
        } else {
            println!(
                "{} off lets go of an output that was held before it",
                if off_lets_go() { "pass" } else { "FAIL" }
            );
        }
    }
    let mut board = board::Board::take().expect("only this thread takes the board");
    let fresh = Progress {
        step: if PLAIN { 8 } else { 0 },
        failed: false,
        ticks: 0,
        wake_ups: 0,
        crash: 0,
    };
    let progress = progress.unwrap_or(fresh);
    println!(
        "     start for step {}, {:?}, GPIO25 is {}",
        progress.step,
        reset::reason(),
        if stayed { "high" } else { "low" }
    );
    if cfg!(feature = "update") && progress.wake_ups == 0 {
        // The other thread takes the cable first. What arrives before that is thrown away.
        cx.sleep(Duration::from_millis(100));
        println!("     ask for an update now");
        cx.sleep(Duration::from_millis(3000));
    }
    let mut test = Test {
        cx: &cx,
        progress,
        began,
    };
    loop {
        test.step(&mut board);
    }
}
