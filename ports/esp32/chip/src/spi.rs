//! SPI2 and SPI3 as master. SPI0 and SPI1 belong to the flash.
//!
//! Not built yet. These are the facts that the driver and the board file have to agree on. The
//! design is in proposals/io-drivers.md. Source: ESP32 Technical Reference Manual 5.9, table 6.9-1
//! and chapter 20.

use core::ops::RangeInclusive;

use crate::peripheral::Peripheral;

/// Section 20.4.2: with the lines on any pin, the settings of table 20.4-1 hold up to an eighth of
/// 80 MHz.
pub const FREQUENCIES_HZ: RangeInclusive<u32> = 100_000..=10_000_000;

/// What the controller holds at once without DMA.
pub const BUFFER: usize = 64;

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
