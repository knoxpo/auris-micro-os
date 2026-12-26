//! The RTC watchdog. It resets the chip when firmware hangs, which is what makes a
//! failed update go back by itself.

use crate::reg;

const CONFIG0: usize = 0x3FF4_808C;
const STAGE0_TIMEOUT: usize = 0x3FF4_8090;
const FEED: usize = 0x3FF4_80A0;
const PROTECT: usize = 0x3FF4_80A4;
const TIMER0_CONFIG: usize = 0x3FF5_F048;
const TIMER0_PROTECT: usize = 0x3FF5_F064;
const KEY: u32 = 0x50D8_3AA1;

/// Slow clock, about 150 kHz. It varies between chips, so timeouts are approximate.
const TICKS_PER_SECOND: u32 = 150_000;

/// Resets the whole chip unless [`stop`] or another `start` comes in time.
pub fn start(seconds: u32) {
    start_ticks(seconds * TICKS_PER_SECOND);
}

fn start_ticks(ticks: u32) {
    // Enabled, stage 0 resets everything, longest reset pulses, no other stage.
    let config = (1 << 31) | (4 << 28) | (7 << 14) | (7 << 11);
    // SAFETY: unlocking, setting and locking the watchdog affects nothing else.
    unsafe {
        reg::write(PROTECT, KEY);
        reg::write(CONFIG0, 0);
        reg::write(STAGE0_TIMEOUT, ticks);
        reg::write(FEED, 1 << 31);
        reg::write(CONFIG0, config);
        reg::write(PROTECT, 0);
    }
}

pub fn stop() {
    // SAFETY: as in `start`.
    unsafe {
        reg::write(PROTECT, KEY);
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

/// Resets the chip within a millisecond.
pub fn reset() -> ! {
    start_ticks(100);
    loop {
        core::hint::spin_loop();
    }
}
