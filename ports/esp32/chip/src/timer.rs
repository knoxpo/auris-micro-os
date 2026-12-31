//! The clock of the system: timer 0 of timer group 0, a 64-bit counter of microseconds with one
//! alarm. It goes on while flash is written. It needs the peripheral clock that `clock::set`
//! leaves.
//!
//! Everything here is inlined or in RAM, so code in RAM may use it while the flash cache is off.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::{clock::PERIPHERAL_HZ, cpu, reg, reset};

const CONFIG: usize = 0x3FF5_F000;
const LOW: usize = 0x3FF5_F004;
const HIGH: usize = 0x3FF5_F008;
const UPDATE: usize = 0x3FF5_F00C;
const ALARM_LOW: usize = 0x3FF5_F010;
const ALARM_HIGH: usize = 0x3FF5_F014;
const LOAD_LOW: usize = 0x3FF5_F018;
const LOAD_HIGH: usize = 0x3FF5_F01C;
const LOAD: usize = 0x3FF5_F020;
const INT_ENABLE: usize = 0x3FF5_F098;
const INT_CLEAR: usize = 0x3FF5_F0A4;

const ENABLED: u32 = 1 << 31;
const COUNT_UP: u32 = 1 << 30;
const DIVIDER: u32 = (PERIPHERAL_HZ / 1_000_000) << 13;
const LEVEL_INTERRUPT: u32 = 1 << 11;
const ALARM: u32 = 1 << 10;
const RUNNING: u32 = ENABLED | COUNT_UP | DIVIDER | LEVEL_INTERRUPT;

/// Kept in RAM, because `set_alarm` runs in thread switches and a register takes longer to read.
static EMULATED: AtomicBool = AtomicBool::new(false);

/// Starts the clock at 0, without an alarm. The runtime does this before the program starts.
pub fn start() {
    EMULATED.store(reset::emulated(), Relaxed);
    // SAFETY: only this module uses the timer. It stands still while the divider changes.
    cpu::masked(|| unsafe {
        reg::write(CONFIG, 0);
        set(0);
        reg::write(INT_CLEAR, 1);
        reg::write(INT_ENABLE, reg::read(INT_ENABLE) | 1);
        reg::write(CONFIG, RUNNING);
    });
}

/// Moves the clock.
///
/// # Safety
/// Only for `start`, for light sleep and for tests, because every deadline would be wrong.
pub unsafe fn set(us: u64) {
    // SAFETY: only this module uses the timer.
    cpu::masked(|| unsafe {
        reg::write(LOAD_LOW, us as u32);
        reg::write(LOAD_HIGH, (us >> 32) as u32);
        reg::write(LOAD, 1);
    });
}

/// Microseconds since the start. Both cores may call it at the same time, without a lock.
#[cfg(feature = "second-core")]
#[inline(always)]
pub fn now() -> u64 {
    // Not closures, because nothing would promise that those are inlined.
    #[inline(always)]
    fn high() -> u32 {
        // SAFETY: reading changes nothing.
        unsafe { reg::read(HIGH) }
    }
    #[inline(always)]
    fn low() -> u32 {
        // SAFETY: as above.
        unsafe { reg::read(LOW) }
    }
    // SAFETY: only this module uses the timer.
    unsafe {
        reg::write(UPDATE, 1 << 31);
        while reg::read(UPDATE) & 1 << 31 != 0 {}
    }
    crate::two_cores::whole_time(high, low)
}

/// Microseconds since the start.
#[cfg(not(feature = "second-core"))]
#[inline(always)]
pub fn now() -> u64 {
    // SAFETY: only this module uses the timer. With interrupts masked, nobody else copies the
    // counter to the two registers in between.
    cpu::masked(|| unsafe {
        reg::write(UPDATE, 1 << 31);
        while reg::read(UPDATE) & 1 << 31 != 0 {}
        u64::from(reg::read(HIGH)) << 32 | u64::from(reg::read(LOW))
    })
}

/// Raises `Source::TIMER` once at this time, or at once if it has passed. Replaces the alarm
/// before. `u64::MAX` means never, and so does everything from 142 years on.
///
/// The chip itself raises an alarm whose time has passed, so there is no need to look at the clock
/// again. That would take longer than all the rest of this.
#[inline(always)]
pub fn set_alarm(mut at: u64) {
    // SAFETY: only this module uses the timer. The alarm is off while its two halves do not
    // match.
    cpu::masked(|| unsafe {
        if EMULATED.load(Relaxed) {
            at = emulated_alarm(at);
        }
        reg::write(CONFIG, RUNNING);
        if comes(at) {
            reg::write(ALARM_LOW, at as u32);
            reg::write(ALARM_HIGH, (at >> 32) as u32);
            reg::write(CONFIG, RUNNING | ALARM);
        }
    });
}

/// Whether an alarm at this time is set at all. From 2^52 microseconds on, which is 142 years, it is
/// not. The emulator counts in nanoseconds and raises an alarm at once if they overflow. The kernel
/// would then set it again without end. The chip does so more than 2^63 ahead, as `chip-test` shows.
#[inline(always)]
pub(crate) fn comes(at: u64) -> bool {
    at >> 52 == 0
}

/// The emulator never raises an alarm whose time has come before it is set. So this moves such a time
/// to the one after the next microsecond. The next one could begin before the alarm is set.
#[inline(always)]
pub(crate) fn in_emulator(at: u64, now: u64) -> u64 {
    at.max(now + 2)
}

/// Once in RAM, instead of a copy in each function that sets an alarm.
#[cold]
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.emulated_alarm")]
fn emulated_alarm(at: u64) -> u64 {
    in_emulator(at, now())
}

/// The handler of `Source::TIMER` must call this, before it sets the next alarm.
#[inline(always)]
pub fn clear_alarm() {
    // SAFETY: only this module uses the timer.
    unsafe { reg::write(INT_CLEAR, 1) };
}

/// When [`set_alarm`] will raise its interrupt, if it has not yet.
#[cfg(feature = "light-sleep")]
pub fn alarm() -> Option<u64> {
    // SAFETY: reading changes nothing. The chip ends `ALARM` itself when it raises the interrupt.
    cpu::masked(|| unsafe {
        let at = u64::from(reg::read(ALARM_HIGH)) << 32 | u64::from(reg::read(ALARM_LOW));
        (reg::read(CONFIG) & ALARM != 0).then_some(at)
    })
}
