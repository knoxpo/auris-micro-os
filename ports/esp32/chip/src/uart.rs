//! UART1 and UART2, for devices with a serial line. UART0 is the console, in `serial` and
//! `console`.
//!
//! The interrupt moves what comes in into a [`Buffer`], also while flash is written. If bytes are
//! dropped or damaged, the buffer marks the place. So a reader gets the bytes before it, then
//! [`Lost`], and only then the bytes after it.
//!
//! Source: ESP32 Technical Reference Manual 5.9, table 6.9-1 and chapter 19, and the list of chip
//! faults. The design is in proposals/io-drivers.md.

use core::ops::RangeInclusive;

use crate::peripheral::Peripheral;

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
mod buffer;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
mod line;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "xtensa")]
mod registers;

pub use buffer::{BUFFER, Lost, Taken};
#[cfg(target_arch = "xtensa")]
pub use line::Sender;
#[cfg(all(target_arch = "xtensa", feature = "light-sleep"))]
pub use registers::any_receives;
#[cfg(all(target_arch = "xtensa", feature = "sleep"))]
pub use registers::any_sends;
#[cfg(target_arch = "xtensa")]
pub use registers::{Uart, hear, on_interrupt};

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

/// A bit after each byte that shows whether one of the others was damaged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parity {
    #[default]
    None,
    Even,
    Odd,
}

/// Speed and frame. A byte always has 8 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    baud: u32,
    parity: Parity,
    stop_bits: u8,
}

impl Config {
    /// # Panics
    /// If `baud` is not one of [`BAUDS`], or `stop_bits` is not 1 or 2. In a constant, that does
    /// not compile.
    pub const fn new(baud: u32, parity: Parity, stop_bits: u8) -> Self {
        assert!(
            *BAUDS.start() <= baud && baud <= *BAUDS.end(),
            "a speed that the UART does not have"
        );
        assert!(stop_bits == 1 || stop_bits == 2, "1 or 2 stop bits");
        Self {
            baud,
            parity,
            stop_bits,
        }
    }

    /// How long this many bytes take on the line, in microseconds, rounded up.
    pub const fn time_us(&self, bytes: u32) -> u64 {
        // The start bit and 8 bits of data.
        let bits = 9 + !matches!(self.parity, Parity::None) as u64 + self.stop_bits as u64;
        self.bits_us(bytes as u64 * bits)
    }

    /// The same for one bit.
    pub const fn bit_us(&self) -> u64 {
        self.bits_us(1)
    }

    const fn bits_us(&self, bits: u64) -> u64 {
        (bits * 1_000_000).div_ceil(self.baud as u64)
    }
}

#[cfg(target_arch = "xtensa")]
use crate::cpu::masked;

/// Tests on a computer have no interrupts.
#[cfg(not(target_arch = "xtensa"))]
fn masked<R>(work: impl FnOnce() -> R) -> R {
    work()
}
