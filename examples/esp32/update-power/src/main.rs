//! Takes signed updates over the cable, and asks the power service first. The same program works on a battery
//! and on mains: `update-power-mains` builds it with `source = "mains"`.
//! `scripts/update_test.sh emulator power` and `board power` run all of its kinds, one after the other.
//!
//! A device needs only two lines of this:
//!
//! ```ignore
//! fn ready() -> Result<(), NotReady> {
//!     if board::enough_power() { Ok(()) } else { Err(NotReady::Power) }
//! }
//! ```
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Duration, ThreadCx,
    power::{Level, Supply},
    println,
    update::{self, Epoch, NotReady, Product},
};
use auris_power::{Battery, Latest};

auris::board!();

const PRODUCT: Product = Product {
    name: "update-power",
    board_revision: 1,
    epoch: Epoch::new(1),
    keys: &[(1, *include_bytes!(concat!(env!("OUT_DIR"), "/key.pub")))],
};

/// Milliseconds since the start.
static NOW: AtomicU32 = AtomicU32::new(0);
/// When the updates asked last, and how often they did.
static ASKED: AtomicU32 = AtomicU32::new(0);
static QUESTIONS: AtomicU32 = AtomicU32::new(0);
/// More questions than there are before the voltage falls for the first time.
const MANY: u32 = 20;
/// What the made-up voltage says.
static MADE_UP: Latest = Latest::new();

#[auris::thread(priority = 3, stack = update::STACK)]
fn updates(cx: ThreadCx) -> ! {
    update::over_cable(cx, &PRODUCT, ready)
}

fn ready() -> Result<(), NotReady> {
    let now = NOW.load(Relaxed);
    let paused = now.wrapping_sub(ASKED.swap(now, Relaxed));
    let many = QUESTIONS.fetch_add(1, Relaxed) > MANY;
    let enough = if cfg!(feature = "made-up") {
        MADE_UP.is_enough(u64::from(now) * 1000)
    } else if cfg!(feature = "late") && !many {
        true
    } else if cfg!(feature = "late") {
        // The question before the restart comes 1.5 s after the last part, and then again and again.
        static RESTART: AtomicU32 = AtomicU32::new(0);
        RESTART.fetch_max(u32::from(paused > 1000), Relaxed);
        RESTART.load(Relaxed) == 0 || board::enough_power()
    } else {
        board::enough_power()
    };
    static LAST: AtomicU32 = AtomicU32::new(2);
    if LAST.swap(enough.into(), Relaxed) != enough.into() {
        let answer = if enough { "yes" } else { "no" };
        println!("update power: enough for the update: {answer}");
    }
    if enough { Ok(()) } else { Err(NotReady::Power) }
}

#[auris::main(priority = 5, stack = 4096, threads = [updates])]
fn watch(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let mut made_up = MadeUp::new();
    let mut last = None;
    for tick in 0u32.. {
        NOW.store((cx.now().as_micros() / 1000) as u32, Relaxed);
        if cfg!(feature = "made-up") {
            made_up.measure();
        } else if tick.is_multiple_of(40) {
            let supply = board.power.measure(&cx);
            if last.replace(supply) != Some(supply) {
                show(supply);
            }
        }
        if tick.is_multiple_of(4) {
            println!("update power: the program runs");
        }
        cx.sleep(Duration::from_millis(50));
    }
    cx.exit()
}

fn show(supply: Supply) {
    match supply {
        Supply::Mains => println!("update power: mains"),
        Supply::Battery {
            level,
            voltage: Ok(reading),
        } => println!(
            "update power: battery, {} mV, {level:?}",
            reading.value.millivolts
        ),
        Supply::Battery {
            voltage: Err(error),
            ..
        } => println!("update power: battery, no voltage: {error:?}"),
    }
}

/// A battery that is only in this program, with the rules of a real one. Its voltage falls for three seconds
/// after some parts of an update, and again as soon as the last part is a while ago.
struct MadeUp {
    rules: Battery,
    /// How often it has fallen because of the number of parts: once at most.
    fell: bool,
    /// Until then it is low.
    low_until: u32,
    level: Level,
}

impl MadeUp {
    const fn new() -> Self {
        Self {
            rules: Battery::new(3500, 3700),
            fell: false,
            low_until: 0,
            level: Level::Unknown,
        }
    }

    fn measure(&mut self) {
        let now = NOW.load(Relaxed);
        if self.level == Level::Enough && QUESTIONS.load(Relaxed) > MANY {
            // The restart asks 1.5 s after the last part.
            let paused = now.wrapping_sub(ASKED.load(Relaxed)) as i32 > 1250;
            if !self.fell || paused {
                self.fell = true;
                self.low_until = now + 3000;
            }
        }
        let millivolts = if now < self.low_until { 3300 } else { 3900 };
        let now = u64::from(now) * 1000;
        let level = self.rules.update(now, Some(millivolts));
        MADE_UP.set(now, level);
        if level != self.level {
            println!("update power: made-up battery, {millivolts} mV, {level:?}");
            self.level = level;
        }
    }
}
