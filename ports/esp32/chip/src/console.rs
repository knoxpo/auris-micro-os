//! Serial output on UART0, polled.

use core::fmt;

use crate::{cpu, reg};

/// The send buffer at its second address. Writes through the usual one can get lost.
const FIFO: usize = 0x6000_0000;
const CLOCK_DIVIDER: usize = 0x3FF4_0014;
const STATUS: usize = 0x3FF4_001C;

pub struct Console;

impl Console {
    /// Sets 115200 baud for the given peripheral clock. The ROM has set up the rest.
    pub fn set_clock(peripheral_hz: u32) {
        Self::flush();
        // The divider is in sixteenths: a whole part, then a 4-bit fraction.
        let sixteenths = peripheral_hz / (115_200 / 16);
        // SAFETY: this register only sets the speed of UART0.
        unsafe {
            reg::write(
                CLOCK_DIVIDER,
                (sixteenths >> 4) | ((sixteenths & 0xF) << 20),
            )
        };
    }

    fn waiting() -> u32 {
        // SAFETY: reading the status changes nothing.
        (unsafe { reg::read(STATUS) } >> 16) & 0xFF
    }

    /// Puts these bytes into the send buffer, if there is room for all of them. No text of another
    /// thread or an interrupt gets between them. At most 126 bytes.
    pub fn send_together(bytes: &[u8]) -> bool {
        cpu::masked(|| {
            let fits = Self::waiting() as usize + bytes.len() <= 126;
            for &byte in bytes.iter().filter(|_| fits) {
                // SAFETY: there is room in the send buffer.
                unsafe { reg::write(FIFO, u32::from(byte)) };
            }
            fits
        })
    }

    /// Waits until everything has left the buffer, plus the byte being sent.
    pub fn flush() {
        while Self::waiting() != 0 {}
        // SAFETY: as above. Bits 24 to 27 are the sender's state, and 0 is idle.
        while (unsafe { reg::read(STATUS) } >> 24) & 0xF != 0 {}
    }
}

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            while Self::waiting() >= 126 {}
            // SAFETY: there is room in the send buffer.
            unsafe { reg::write(FIFO, u32::from(byte)) };
        }
        Ok(())
    }
}

#[cfg(feature = "light-sleep")]
impl Console {
    /// Whether everything was sent, up to the last bit.
    pub fn is_done() -> bool {
        // SAFETY: as in `flush`.
        Self::waiting() == 0 && (unsafe { reg::read(STATUS) } >> 24) & 0xF == 0
    }
}
