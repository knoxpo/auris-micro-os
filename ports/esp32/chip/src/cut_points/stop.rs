//! The part that stops the chip.

use core::{
    fmt::Write,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_boot::Flash;

use super::{
    Finder, Operation,
    hooked::plain_flash::{RomFlash, running_slot},
    step, steps,
};
use crate::{FLASH, LAYOUT, SETTINGS, console::Console, cpu, reg, serial, watchdog};

/// The second timer group has a watchdog that nothing else uses.
const TIMER1_CONFIG: usize = 0x3FF6_0048;
const TIMER1_DIVIDER: usize = 0x3FF6_004C;
const TIMER1_TIMEOUT: usize = 0x3FF6_0050;
const TIMER1_FEED: usize = 0x3FF6_0060;
const TIMER1_PROTECT: usize = 0x3FF6_0064;
const KEY: u32 = 0x50D8_3AA1;
const CLOCKS: usize = 0x3FF0_00C0;
const RESETS: usize = 0x3FF0_00C4;
const TIMER_GROUP_1: u32 = 1 << 15;
const CLOCK_CONFIG: usize = 0x3FF4_8070;

/// What an erase of one sector and the check of the image usually take, in microseconds. A write is
/// measured, with ones that change nothing.
const ERASE_US: u32 = 20_000;
const CHECK_US: u32 = 100_000;
/// How long the bootloader waits for the computer to ask.
const ASK_MS: u32 = 500;
/// The worst that this does to one sector is about 3,000 erases, of 100,000 that it lasts.
const OVER_AND_OVER_US: u32 = 60_000_000;
/// How long a write lasts in small steps after each erase. An erase is short beside it.
const ROUND_US: u32 = 200_000;
/// As much as one write of a page.
const PAGE: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Before,
    After,
    During,
    Repeat,
}

#[derive(Clone, Copy)]
struct Request {
    point: u8,
    way: Way,
    /// So many operations of this point pass before.
    skip: u8,
    percent: u8,
}

/// `cut 05 d 000 040`
const LINE: usize = 16;

struct State {
    line: [u8; LINE],
    length: usize,
    request: Option<Request>,
    finder: Finder,
}

/// Flash is used by one thread at a time with interrupts masked, and input by one thread. Each access
/// here masks them too.
struct Shared(core::cell::UnsafeCell<State>);
// SAFETY: `with` is the only access, on one core with interrupts masked.
unsafe impl Sync for Shared {}
static STATE: Shared = Shared(core::cell::UnsafeCell::new(State {
    line: [0; LINE],
    length: 0,
    request: None,
    finder: Finder::new(),
}));
/// The point after whose operation the chip has to stand still, or 0.
static STOP_AFTER: AtomicU32 = AtomicU32::new(0);
/// The cycle counter when the watchdog started, and the point that it is for, or 0.
static ARMED_AT: AtomicU32 = AtomicU32::new(0);
static ARMED: AtomicU32 = AtomicU32::new(0);

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    // SAFETY: see `Shared`. `work` never calls `with`.
    cpu::masked(|| work(unsafe { &mut *STATE.0.get() }))
}

/// One function for every message, because the bootloader has little room.
#[inline(never)]
fn say(text: &str, number: u32, rest: &str) {
    // Text of a thread may be in the middle of a line.
    let _ = writeln!(Console, "\ncut points: {text}{number}{rest}");
    Console::flush();
}

/// Takes each byte of input, beside whoever reads it.
pub fn heard(byte: u8) {
    let request = with(|state| {
        if byte != b'\n' {
            if let Some(place) = state.line.get_mut(state.length) {
                *place = byte;
            }
            state.length = state.length.saturating_add(1);
            return None;
        }
        let whole = core::mem::take(&mut state.length) == LINE;
        let request = whole.then(|| parse(&state.line)).flatten()?;
        state.request = Some(request);
        Some(request)
    });
    if let Some(r) = request {
        say("asked for point ", r.point.into(), name(r.way));
        // Nothing is written during the trial, so there is no operation to wait for.
        if r.point == 8 {
            stand_still(8, ", in the trial");
        }
    }
}

fn parse(line: &[u8; LINE]) -> Option<Request> {
    // By hand, because the bootloader has no room for the one of `core`.
    let number = |from: usize, to: usize| -> Option<u8> {
        let mut digits = line.iter().take(to).skip(from);
        digits.try_fold(0u8, |n, c| {
            let digit = c.checked_sub(b'0').filter(|d| *d < 10)?;
            n.checked_mul(10)?.checked_add(digit)
        })
    };
    if &line[..4] != b"cut " {
        return None;
    }
    Some(Request {
        point: number(4, 6).filter(|p| (1..=11).contains(p))?,
        way: match line[7] {
            b'b' => Way::Before,
            b'a' => Way::After,
            b'd' => Way::During,
            b'r' => Way::Repeat,
            _ => return None,
        },
        skip: number(9, 12)?,
        percent: number(13, 16).filter(|p| (1..=100).contains(p))?,
    })
}

fn name(way: Way) -> &'static str {
    match way {
        Way::Before => ", before",
        Way::After => ", after",
        Way::During => ", during",
        Way::Repeat => ", over and over",
    }
}

/// Comes before each operation. `data` is what a write is about to store.
pub fn before(flash: &mut RomFlash, operation: Operation, data: &[u8]) {
    let running = running_slot();
    let point = with(|state| {
        let settings = SETTINGS;
        state
            .finder
            .next(&LAYOUT, FLASH.update_progress, settings, running, operation)
    });
    let Some(point) = point else {
        return;
    };
    // The check of the image was over before the watchdog came.
    if ARMED.load(Relaxed) == 3 && point == 4 {
        over(3);
    }
    // The bootloader reads no input, so the computer hears that it may ask now.
    if point == 11 && with(|state| state.request.is_none()) {
        say("point ", 11, " is next");
        let begin = cpu::cycles();
        while with(|state| state.request.is_none())
            && cpu::cycles().wrapping_sub(begin) < ASK_MS * 1000 * cycles_per_us()
        {
            // It passes each byte to `heard`.
            serial::poll();
        }
    }
    let request = with(|state| {
        let request = state.request.as_mut().filter(|r| r.point == point)?;
        if let Some(left) = request.skip.checked_sub(1) {
            request.skip = left;
            return None;
        }
        state.request.take()
    });
    let Some(request) = request else {
        return;
    };
    match request.way {
        Way::Before => stand_still(point, ", before the operation"),
        Way::After => STOP_AFTER.store(u32::from(point), Relaxed),
        Way::During => {
            let usual = match operation {
                Operation::Erase(_) => ERASE_US * cycles_per_us(),
                Operation::Read(_) => CHECK_US * cycles_per_us(),
                Operation::Program(at, length) => time_of_write(flash, at, length),
            };
            let cycles = (usual / 100 * u32::from(request.percent)).max(1);
            let us = cycles / cycles_per_us();
            say("a reset comes in the middle, after ", us, " us");
            ARMED.store(u32::from(point), Relaxed);
            ARMED_AT.store(cpu::cycles(), Relaxed);
            arm(cycles);
        }
        Way::Repeat => repeat(flash, request, operation, data),
    }
}

/// Comes after each write and erase that worked.
pub fn after() {
    // The check goes on for many operations.
    let armed = ARMED.load(Relaxed);
    if armed != 0 && armed != 3 {
        over(armed);
    }
    let point = STOP_AFTER.load(Relaxed);
    if point != 0 {
        stand_still(point as u8, ", after the operation");
    }
}

/// Comes before the reset by the program.
pub fn restart() {
    let asked = with(|state| {
        state.finder.is_selected() && state.request.as_ref().is_some_and(|r| r.point == 7)
    });
    if asked {
        stand_still(7, ", before the restart");
    }
}

fn over(point: u32) -> ! {
    let cycles = cpu::cycles().wrapping_sub(ARMED_AT.load(Relaxed));
    disarm();
    let us = cycles / cycles_per_us();
    say("missed, it was over after ", us, " us");
    stand_still(point as u8, ", after the operation")
}

/// Nothing runs any more, and no watchdog ends it. Only a reset or a loss of power does.
fn stand_still(point: u8, place: &str) -> ! {
    cpu::masked(|| {
        watchdog::stop();
        say("stopped at point ", point.into(), place);
        loop {
            core::hint::spin_loop();
        }
    })
}

/// How long a write of this length takes. Ones leave each bit as it is, and nothing is stored there yet.
fn time_of_write(flash: &mut RomFlash, at: u32, length: usize) -> u32 {
    let begin = cpu::cycles();
    let _ = flash.program(at, &[0xFF; PAGE][..length.min(PAGE)]);
    cpu::cycles().wrapping_sub(begin)
}

/// Counts microseconds for longer than the cycle counter does. Somebody has to ask every few seconds.
struct Clock {
    us: u32,
    counted: u32,
}

impl Clock {
    #[inline(never)]
    fn us(&mut self) -> u32 {
        let passed = cpu::cycles().wrapping_sub(self.counted) / cycles_per_us();
        self.us += passed;
        self.counted = self.counted.wrapping_add(passed * cycles_per_us());
        self.us
    }
}

fn repeat(flash: &mut RomFlash, request: Request, operation: Operation, data: &[u8]) -> ! {
    watchdog::stop();
    let point = request.point;
    say("point ", point.into(), " over and over");
    let mut old = [0; 64];
    let mut clock = Clock {
        us: 0,
        counted: cpu::cycles(),
    };
    let (Operation::Read(at) | Operation::Erase(at) | Operation::Program(at, _)) = operation;
    let _ = flash.read(at, &mut old);
    // The confirmation, the mark and the settings share their sector with the rest of what is valid, and
    // most pages of the image with the ones before. Those are never erased here, so they are written once.
    let alone = at.is_multiple_of(LAYOUT.sector_size) && matches!(point, 2 | 4 | 6);
    let whole = if alone {
        ROUND_US
    } else {
        OVER_AND_OVER_US / 100 * u32::from(request.percent)
    };
    let hold = whole / steps(data).max(1);
    // In the emulator, a write takes no time, so a round of 0.2 s would be 100,000 writes there.
    let most = if alone { 20 } else { u32::MAX };
    let mut rounds = 0;
    while clock.us() < OVER_AND_OVER_US {
        let begin = clock.us();
        if let Operation::Read(_) = operation {
            let _ = flash.read(at, &mut old);
        } else if let Operation::Erase(_) = operation {
            // The first time, they are there.
            if rounds > 0 {
                let _ = flash.program(at, &old);
            }
            let _ = flash.erase_sector(at);
        } else {
            if alone && rounds > 0 {
                let _ = flash.erase_sector(at);
            }
            let erased = clock.us();
            slowly(flash, at, data, (hold, most), &mut clock);
            // The first round had no erase.
            if alone && rounds == 1 {
                let share = (erased - begin) * 100 / (clock.us() - begin).max(1);
                say("the erase is ", share, " percent of a round");
            }
        }
        rounds += 1;
    }
    say("done over and over at point ", point.into(), "");
    stand_still(point, ", after the operation")
}

/// Stores `data` bit by bit. Each small write is repeated for `hold` microseconds, or `most` times, so
/// one is always under way.
fn slowly(flash: &mut RomFlash, at: u32, data: &[u8], (hold, most): (u32, u32), clock: &mut Clock) {
    let mut number = 0;
    while let Some((word, bytes)) = step(data, number) {
        let end = clock.us() + hold;
        for _ in 0..most {
            let _ = flash.program(at + word, &bytes);
            if clock.us() >= end {
                break;
            }
        }
        number += 1;
    }
}

/// 240 in a program and 40 in the bootloader, which runs from the crystal.
fn cycles_per_us() -> u32 {
    if from_pll() { 240 } else { 40 }
}

fn from_pll() -> bool {
    // SAFETY: reading the register changes nothing.
    (unsafe { reg::read(CLOCK_CONFIG) } >> 27) & 3 == 1
}

/// Resets the digital part of the chip after so many cycles, whatever it does then.
fn arm(cycles: u32) {
    // The peripheral clock is a third of that of the processor with the PLL, and the same without it. The
    // watchdog counts every second pulse.
    let ticks = cycles / if from_pll() { 6 } else { 2 };
    // SAFETY: nothing else uses this timer group, and the shared registers keep their other bits. Stage 0
    // resets the system, with the longest pulse. There is no other stage.
    unsafe {
        reg::write(CLOCKS, reg::read(CLOCKS) | TIMER_GROUP_1);
        reg::write(RESETS, reg::read(RESETS) & !TIMER_GROUP_1);
        reg::write(TIMER1_PROTECT, KEY);
        reg::write(TIMER1_CONFIG, 0);
        reg::write(TIMER1_DIVIDER, 2 << 16);
        reg::write(TIMER1_TIMEOUT, ticks.max(1));
        reg::write(TIMER1_CONFIG, 1 << 31 | 3 << 29 | 7 << 18 | 7 << 15);
        reg::write(TIMER1_FEED, 1);
        reg::write(TIMER1_PROTECT, 0);
    }
}

fn disarm() {
    // SAFETY: as in `arm`.
    unsafe {
        reg::write(TIMER1_PROTECT, KEY);
        reg::write(TIMER1_CONFIG, 0);
        reg::write(TIMER1_PROTECT, 0);
    }
}
