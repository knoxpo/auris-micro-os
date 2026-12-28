//! UART1 and UART2, for devices with a serial line. UART0 is the console, in `serial` and
//! `console`.
//!
//! Not built yet. These are the facts that the driver and the board file have to agree on. The
//! design is in proposals/io-drivers.md. Source: ESP32 Technical Reference Manual 5.9, table 6.9-1
//! and chapter 19.

use core::ops::RangeInclusive;

use crate::peripheral::Peripheral;

/// Bits per second that a board file may ask for.
pub const BAUDS: RangeInclusive<u32> = 300..=921_600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    One = 1,
    Two = 2,
}

impl Port {
    pub const fn peripheral(self) -> Peripheral {
        match self {
            Self::One => Peripheral::Uart1,
            Self::Two => Peripheral::Uart2,
        }
    }

    pub const fn base(self) -> usize {
        match self {
            Self::One => 0x3FF5_0000,
            Self::Two => 0x3FF6_E000,
        }
    }

    /// In the GPIO matrix. The same number is the output to the pin and the input from it.
    pub const fn signal(self) -> u32 {
        match self {
            Self::One => 17,
            Self::Two => 198,
        }
    }
}
