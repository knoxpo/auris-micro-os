//! PWM with the high-speed half of the LED PWM controller.
//!
//! Not built yet. These are the facts that the driver and the board file have to agree on. The
//! design is in proposals/io-drivers.md. Source: ESP32 Technical Reference Manual 5.9, table 6.9-1
//! and chapter 28.

use core::ops::RangeInclusive;

pub const BASE: usize = 0x3FF5_9000;
/// How many pins can have PWM at once.
pub const OUTPUTS: u8 = 8;
/// How many different frequencies they can have together.
pub const TIMERS: u8 = 4;
pub const FREQUENCIES_HZ: RangeInclusive<u32> = 10..=40_000;

/// The number of this output in the GPIO matrix.
///
/// # Panics
/// If there is no such output.
pub const fn signal(output: u8) -> u32 {
    assert!(output < OUTPUTS, "the chip has no such PWM output");
    71 + output as u32
}
