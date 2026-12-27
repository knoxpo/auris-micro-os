//! The handler of the timer's alarm, in RAM. It repeats if asked, and can do more each time.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_chip_esp32::{cpu, timer};
use auris_runtime_esp32::interrupt;

use crate::asm;

static PERIOD: AtomicU32 = AtomicU32::new(0);
static COUNT: AtomicU32 = AtomicU32::new(0);
static LATE: AtomicU32 = AtomicU32::new(0);
static GAP: AtomicU32 = AtomicU32::new(0);
static CLOBBER: AtomicU32 = AtomicU32::new(0);
static SWITCH: AtomicU32 = AtomicU32::new(0);
/// When the next alarm is due and when the last one came. The low half of the time is enough.
static DUE: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU32 = AtomicU32::new(0);

/// Starts counting anew, every so many microseconds, or only when `expect` says so if 0.
pub fn start(period: u32) {
    cpu::masked(|| {
        COUNT.store(0, Relaxed);
        GAP.store(0, Relaxed);
        PERIOD.store(period, Relaxed);
        LAST.store(timer::now() as u32, Relaxed);
    });
    if period > 0 {
        expect(timer::now() + u64::from(period));
    }
}

/// Also ruins the registers that a handler may use, and asks for a thread switch.
pub fn also(clobber: bool, switch: bool) {
    CLOBBER.store(clobber.into(), Relaxed);
    SWITCH.store(switch.into(), Relaxed);
}

pub fn stop() {
    cpu::masked(|| {
        PERIOD.store(0, Relaxed);
        timer::set_alarm(u64::MAX);
        timer::clear_alarm();
    });
}

pub fn expect(at: u64) {
    cpu::masked(|| {
        DUE.store(at as u32, Relaxed);
        timer::set_alarm(at);
    });
}

/// How many alarms came, and how late the last one was.
pub fn seen() -> (u32, u32) {
    (COUNT.load(Relaxed), LATE.load(Relaxed))
}

pub fn largest_gap() -> u32 {
    GAP.load(Relaxed)
}

#[unsafe(link_section = ".rwtext.chip_test.on_alarm")]
pub fn on_alarm() {
    timer::clear_alarm();
    let now = timer::now();
    let late = (now as u32).wrapping_sub(DUE.load(Relaxed));
    LATE.store(late, Relaxed);
    COUNT.store(COUNT.load(Relaxed) + 1, Relaxed);
    let gap = (now as u32).wrapping_sub(LAST.swap(now as u32, Relaxed));
    GAP.store(gap.max(GAP.load(Relaxed)), Relaxed);
    let period = PERIOD.load(Relaxed);
    if period > 0 {
        let next = now - u64::from(late) + u64::from(period);
        DUE.store(next as u32, Relaxed);
        timer::set_alarm(next);
    }
    if CLOBBER.load(Relaxed) != 0 {
        // SAFETY: only changes registers that a handler may change.
        unsafe { asm::clobber() };
    }
    if SWITCH.load(Relaxed) != 0 {
        interrupt::request_switch();
    }
}
