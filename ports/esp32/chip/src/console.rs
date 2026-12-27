//! Serial output on UART0, polled.

use core::fmt;

use crate::reg;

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

    /// Sends these bytes as they are. Returns when all of them are in the send buffer.
    pub fn send(bytes: &[u8]) {
        for &byte in bytes {
            while Self::waiting() >= 126 {}
            // SAFETY: there is room in the send buffer.
            unsafe { reg::write(FIFO, u32::from(byte)) };
        }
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
        Self::send(s.as_bytes());
        Ok(())
    }
}
