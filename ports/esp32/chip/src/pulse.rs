//! Pulse capture: how long a pin was high and low, measured by a receiver of [`rmt`](crate::rmt).
//!
//! Not built yet. These are the facts that the driver and the board file have to agree on. The
//! design is in proposals/io-drivers.md. Source: ESP32 Technical Reference Manual 5.9, chapter 30.

use core::ops::RangeInclusive;

use crate::rmt;

/// How many pins can be measured at once.
pub const INPUTS: u8 = rmt::PULSES.len() as u8;

/// The longest level that an input can be set up for. A level has 15 bits in the memory, and here a
/// step lasts 1, 2 or 3 us.
pub const LONGEST_US: RangeInclusive<u32> = 10..=98_000;

/// How long one step has to be so that this level fits.
pub const fn step_us(longest_us: u32) -> u32 {
    longest_us.div_ceil(0x7FFF)
}

const _: () = assert!(step_us(*LONGEST_US.end()) == 3 && step_us(32_767) == 1);
