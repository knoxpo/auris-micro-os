//! Timer 1 of timer group 0: a second counter of microseconds with an alarm of its own. The kernel
//! does not use it, so a test can check the kernel's clock and alarm against it.

use crate::{clock::PERIPHERAL_HZ, cpu, reg, reset, timer};

const CONFIG: usize = 0x3FF5_F024;
const LOW: usize = 0x3FF5_F028;
const HIGH: usize = 0x3FF5_F02C;
const UPDATE: usize = 0x3FF5_F030;
const ALARM_LOW: usize = 0x3FF5_F034;
const ALARM_HIGH: usize = 0x3FF5_F038;
const LOAD_LOW: usize = 0x3FF5_F03C;
const LOAD_HIGH: usize = 0x3FF5_F040;
const LOAD: usize = 0x3FF5_F044;
const INT_ENABLE: usize = 0x3FF5_F098;
const INT_CLEAR: usize = 0x3FF5_F0A4;
const INTERRUPT: u32 = 1 << 1;

const ALARM: u32 = 1 << 10;
/// Enabled, counts up, one step per microsecond, and the alarm interrupts.
const RUNNING: u32 = 1 << 31 | 1 << 30 | (PERIPHERAL_HZ / 1_000_000) << 13 | 1 << 11;

/// Starts at 0, without an alarm.
pub fn start() {
    // SAFETY: only this module uses the timer, and the shared register keeps its other bits.
    cpu::masked(|| unsafe {
        reg::write(CONFIG, 0);
        reg::write(LOAD_LOW, 0);
        reg::write(LOAD_HIGH, 0);
        reg::write(LOAD, 1);
        reg::write(INT_CLEAR, INTERRUPT);
        reg::write(INT_ENABLE, reg::read(INT_ENABLE) | INTERRUPT);
        reg::write(CONFIG, RUNNING);
    });
}

/// Microseconds since the start.
pub fn now() -> u64 {
    // SAFETY: only this module uses the timer. With interrupts masked, nobody else copies the
    // counter to the two registers in between.
    cpu::masked(|| unsafe {
        reg::write(UPDATE, 1 << 31);
        while reg::read(UPDATE) & 1 << 31 != 0 {}
        u64::from(reg::read(HIGH)) << 32 | u64::from(reg::read(LOW))
    })
}

/// Raises `Source::SECOND_TIMER` once at this time, or at once if it has passed. Replaces the
/// alarm before, and clears its interrupt. `u64::MAX` means never: the chip itself would take it for
/// a time that has just passed, and interrupt without end. The emulator does not show that.
pub fn set_alarm(mut at: u64) {
    // SAFETY: only this module uses the timer. The alarm is off while its two halves do not
    // match.
    cpu::masked(|| unsafe {
        if reset::emulated() {
            at = timer::in_emulator(at, now());
        }
        reg::write(CONFIG, RUNNING);
        reg::write(INT_CLEAR, INTERRUPT);
        if at != u64::MAX {
            reg::write(ALARM_LOW, at as u32);
            reg::write(ALARM_HIGH, (at >> 32) as u32);
            reg::write(CONFIG, RUNNING | ALARM);
        }
    });
}
