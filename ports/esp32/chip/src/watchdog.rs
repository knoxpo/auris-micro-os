//! The RTC watchdog. It resets the chip when firmware hangs, which is what makes a
//! failed update go back by itself.

use crate::reg;

// Without core 1, or for the way into sleep and the end of pretended sleep.
#[cfg(any(not(feature = "second-core"), feature = "sleep"))]
const OPTIONS0: usize = 0x3FF4_8000;
#[cfg(any(not(feature = "second-core"), feature = "sleep"))]
pub(crate) const SYSTEM_RESET: u32 = 1 << 31;
const CONFIG0: usize = 0x3FF4_808C;
const STAGE0_TIMEOUT: usize = 0x3FF4_8090;
const FEED: usize = 0x3FF4_80A0;
const PROTECT: usize = 0x3FF4_80A4;
const TIMER0_CONFIG: usize = 0x3FF5_F048;
const TIMER0_PROTECT: usize = 0x3FF5_F064;
const KEY: u32 = 0x50D8_3AA1;

const REGULATOR: usize = 0x3FF4_807C;
/// Slows the slow clock down as far as it goes. After a reset it runs more than twice as fast.
const SLOW_CLOCK_TRIM: u32 = 0xFF << 14;
/// Slow clock with that trim, about 150 kHz. It varies between chips, so timeouts are approximate.
const TICKS_PER_SECOND: u32 = 150_000;

/// Every change begins with this. Core 1 must not: it could lock the registers again in the middle of a change by core 0,
/// and its own feed would hide that core 0 hangs.
///
/// # Safety
/// Only in here, and `PROTECT` has to be 0 again in the end.
#[inline(always)]
#[cfg_attr(feature = "second-core", track_caller)]
unsafe fn unlock() {
    #[cfg(feature = "second-core")]
    crate::second_core::only_core_0();
    // SAFETY: only lets this module change the watchdog.
    unsafe { reg::write(PROTECT, KEY) };
}

/// Resets the whole chip unless [`stop`] or another `start` comes in time.
pub fn start(seconds: u32) {
    // Enabled, stage 0 resets everything, longest reset pulses, no other stage.
    let config = (1 << 31) | (4 << 28) | (7 << 14) | (7 << 11);
    // SAFETY: unlocking, setting and locking the watchdog affects nothing else. The trim shares
    // its register only with settings that `clock::set` makes at start.
    unsafe {
        unlock();
        reg::write(CONFIG0, 0);
        reg::write(REGULATOR, reg::read(REGULATOR) | SLOW_CLOCK_TRIM);
        reg::write(STAGE0_TIMEOUT, seconds * TICKS_PER_SECOND);
        reg::write(CONFIG0, config);
        // Last. Between off and on, a watchdog that ran before often misses it. Its count is then
        // behind the new time already, and the reset does not come for hours. `chip-test` checks this.
        reg::write(FEED, 1 << 31);
        reg::write(PROTECT, 0);
    }
}

/// Starts the time that [`start`] gave anew.
pub fn feed() {
    // SAFETY: as in `start`.
    unsafe {
        unlock();
        reg::write(FEED, 1 << 31);
        reg::write(PROTECT, 0);
    }
}

pub fn stop() {
    // SAFETY: as in `start`.
    unsafe {
        unlock();
        reg::write(FEED, 1 << 31);
        reg::write(CONFIG0, 0);
        reg::write(PROTECT, 0);
    }
}

/// Turns off the second watchdog, which the ROM starts before the bootloader runs.
pub fn stop_rom_timer() {
    // SAFETY: timer group 0's watchdog is used by nothing else this early.
    unsafe {
        reg::write(TIMER0_PROTECT, KEY);
        reg::write(TIMER0_CONFIG, 0);
        reg::write(TIMER0_PROTECT, 0);
    }
}

/// Resets the chip now.
#[cfg(feature = "second-core")]
pub fn reset() -> ! {
    // An ordinary restart is no wake-up, and there both look the same.
    #[cfg(feature = "pretended-sleep")]
    crate::sleep::forget_note();
    crate::second_core::take_over();
    crate::second_core::restart()
}

/// Resets the chip now.
#[cfg(not(feature = "second-core"))]
pub fn reset() -> ! {
    // An ordinary restart is no wake-up, and there both look the same.
    #[cfg(feature = "pretended-sleep")]
    crate::sleep::forget_note();
    reset_now()
}

/// The reset without that, for the end of pretended sleep. Nothing sleeps while core 1 runs, so it is in reset.
#[cfg(any(not(feature = "second-core"), feature = "sleep"))]
#[inline(always)]
pub(crate) fn reset_now() -> ! {
    // A short watchdog would do it too, but it stays armed and fires again before the
    // bootloader runs. This one only counts if the reset below fails.
    start(5);
    // The ROM expects it, and this reset leaves the clock as it is.
    crate::clock::use_crystal();
    // SAFETY: asks for a reset of the digital system. Nothing after it matters.
    unsafe { reg::write(OPTIONS0, reg::read(OPTIONS0) | SYSTEM_RESET) };
    loop {
        core::hint::spin_loop();
    }
}

/// Stops it for a long light sleep, because it runs on the slow clock. [`go_on`] takes the result.
#[cfg(feature = "light-sleep")]
pub fn pause() -> Option<u32> {
    // SAFETY: reading changes nothing.
    let (config, limit) = unsafe { (reg::read(CONFIG0), reg::read(STAGE0_TIMEOUT)) };
    let is_on = config & 1 << 31 != 0;
    is_on.then(|| {
        stop();
        limit / TICKS_PER_SECOND
    })
}

/// Starts it again with its whole time, if it ran before [`pause`].
#[cfg(feature = "light-sleep")]
pub fn go_on(seconds: Option<u32>) {
    if let Some(seconds) = seconds {
        start(seconds);
    }
}
