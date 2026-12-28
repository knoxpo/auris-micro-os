//! SPI2 and SPI3 as the main device of a bus. SPI0 and SPI1 belong to the flash.
//!
//! Bytes go in pieces of up to 64, which is what the controller holds without DMA. The clock pauses
//! between two pieces, and no device minds that. Most significant bit first.
//!
//! The chip select is an ordinary output, so any number of devices can share a bus. It goes low half
//! a clock before the first edge at the earliest, and high half a clock after the last one.
//!
//! The lines go through the pin matrix, so any pin works. That delays the input by two cycles of
//! 80 MHz, which is why the clock ends at 10 MHz. The few pins that are wired straight to a
//! controller could go faster, but nothing here uses that.
//!
//! No chip fault in Espressif's list is about SPI without DMA. The two about buffers that are read
//! at one address, 3.16 and 3.21, do not apply: each word of the buffer has its own.
//!
//! Source: ESP32 Technical Reference Manual 5.9, table 6.9-1 for the signals, and chapter 20.

use core::ops::RangeInclusive;

use embedded_hal::spi::ErrorKind;

use crate::peripheral::Peripheral;

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
mod transfer;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "xtensa")]
mod registers;
#[cfg(target_arch = "xtensa")]
pub use registers::{Spi, hear, on_interrupt};

/// Section 20.4.2: with the lines on any pin, the settings of table 20.4-1 hold up to an eighth of
/// 80 MHz.
pub const FREQUENCIES_HZ: RangeInclusive<u32> = 100_000..=10_000_000;

/// What the controller holds at once without DMA.
pub const BUFFER: usize = 64;

/// The clock of the peripherals.
const CLOCK_MHZ: u32 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Two = 2,
    Three = 3,
}

/// Numbers in the GPIO matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signals {
    pub clock: u32,
    /// Q in the manual: from the device.
    pub miso: u32,
    /// D in the manual: to the device.
    pub mosi: u32,
}

impl Bus {
    pub const fn peripheral(self) -> Peripheral {
        match self {
            Self::Two => Peripheral::Spi2,
            Self::Three => Peripheral::Spi3,
        }
    }

    pub const fn base(self) -> usize {
        match self {
            Self::Two => 0x3FF6_4000,
            Self::Three => 0x3FF6_5000,
        }
    }

    pub const fn signals(self) -> Signals {
        let first = match self {
            Self::Two => 8,
            Self::Three => 63,
        };
        Signals {
            clock: first,
            miso: first + 1,
            mosi: first + 2,
        }
    }
}

/// How a device wants to be talked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// One clock takes this many cycles of 80 MHz.
    cycles: u32,
    /// The clock register that makes them.
    clock: u32,
    mode: u8,
}

impl Settings {
    /// The clock is as close to `frequency_hz` as the controller can get, and never faster. `mode` is
    /// 0 to 3, as datasheets number them. `None` if either is out of range.
    pub fn new(frequency_hz: u32, mode: u8) -> Option<Self> {
        if !FREQUENCIES_HZ.contains(&frequency_hz) || mode > 3 {
            return None;
        }
        let wanted = (CLOCK_MHZ * 1_000_000).div_ceil(frequency_hz);
        // Two dividers in a row. The second one also makes the shape of the clock, which is only
        // symmetric if it is even. If not, a smaller first divider makes the error smaller. With 3, the
        // clock would be high for only a third of the time.
        let (count, before) = (2..=64)
            .filter(|&count| count != 3)
            .map(|count| (count, wanted.div_ceil(count)))
            .min_by_key(|&(count, before)| (count * before, count % 2 * before, before))?;
        Some(Self {
            cycles: count * before,
            clock: (before - 1) << 18 | (count - 1) << 12 | (count / 2 - 1) << 6 | (count - 1),
            mode,
        })
    }

    /// The level of the clock between two transfers.
    const fn idles_high(self) -> bool {
        self.mode & 2 != 0
    }

    /// New data comes with the rising clock, and is read with the falling one.
    const fn changes_on_rise(self) -> bool {
        matches!(self.mode, 1 | 2)
    }

    /// How long this many clocks take at least, in whole microseconds.
    const fn time_us(self, clocks: u32) -> u32 {
        (clocks * self.cycles).div_ceil(CLOCK_MHZ)
    }
}

/// Why a transfer failed. SPI has no way to notice that a device is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The controller did not finish in time. It makes the clock itself, so only a fault can cause
    /// this. It was reset, and the next transfer starts from the beginning.
    Stuck,
}

impl embedded_hal::spi::Error for Error {
    fn kind(&self) -> ErrorKind {
        ErrorKind::Other
    }
}

/// How the thread of a transfer passes the time.
pub trait Wait {
    /// Returns at `until` in the time of `timer`, or when the controller interrupts. May return
    /// earlier.
    fn wait(&mut self, until: u64);
    /// Returns after this many microseconds, and not before.
    fn pause(&mut self, us: u32);
}
