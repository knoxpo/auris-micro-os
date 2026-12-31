//! I2C as the only master of a bus, on either of the chip's two controllers.
//!
//! [`I2c`] offers the `embedded-hal` traits, blocking and async. Both run the same steps: one
//! address, up to 32 bytes, or the stop at a time. Between two steps the controller holds the
//! clock low, so it does not matter how late the program goes on. The interrupt handler only wakes
//! the program and touches no data. So a future that is dropped or forgotten leaves nothing behind
//! that could still write to its buffers. The device may take the clocks that free the bus for
//! data: after a write that failed or was dropped, the last byte that it stored is unknown.
//!
//! A device may hold the clock low for up to [`Config::stretch_us`] at a time. All of that in one
//! step, which is the address or up to 32 bytes, may take about as long as one full hold for each
//! byte and one more. After an error, the driver frees the bus: it clocks a device that hangs in the middle of a byte until it lets go,
//! and sends a stop. The error is [`Error::ClockStuck`] or [`Error::DataStuck`] if that did not
//! help, and the next transfer tries it again first.
//!
//! The chip's own pull-ups are always on. They are about 45 kOhm, which is too weak for real wires
//! and devices: those need resistors of a few kOhm.

use core::ops::RangeInclusive;

use embedded_hal::i2c::{ErrorKind, NoAcknowledgeSource};

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
mod timing;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
mod transfer;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "xtensa")]
mod registers;
#[cfg(target_arch = "xtensa")]
pub use registers::{I2c, on_interrupt};

/// The two controllers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Zero = 0,
    One = 1,
}

/// What [`Config::frequency_hz`] can be.
pub const FREQUENCIES_HZ: RangeInclusive<u32> = 10_000..=400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// One of [`FREQUENCIES_HZ`]. The bus is never faster than this.
    pub frequency_hz: u32,
    /// How long a device may hold the clock low at a time. On average, once for each byte. At most about 13,000, because the
    /// controller cannot count further.
    pub stretch_us: u32,
}

impl Config {
    /// With 10 ms for a device that holds the clock.
    pub const fn new(frequency_hz: u32) -> Self {
        Self {
            frequency_hz,
            stretch_us: 10_000,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new(100_000)
    }
}

/// Why a bus cannot start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    Frequency,
    Stretch,
    /// Both lines on one pin, or a pin that is only an input.
    Pins,
    /// Another [`I2c`] has this controller.
    InUse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No device answers to this address.
    NoDevice,
    /// The device did not accept a byte.
    Refused,
    /// The data line was low when it should have been high.
    ArbitrationLost,
    /// The clock was low for too long, or the controller did not finish in time.
    Timeout,
    /// Something holds the clock line low, and only it can let go.
    ClockStuck,
    /// Something holds the data line low, and clocking did not help.
    DataStuck,
    /// The address has more than 7 bits. Nothing was sent.
    Address,
    /// Reading no bytes at all is not possible in I2C. Nothing was sent.
    EmptyRead,
    /// The controller reported the end, but bytes are missing.
    Incomplete,
    /// Somebody else has the controller, with other pins or another speed. Nothing was sent. Only a
    /// bus that threads share says this. [`I2c::new`] says [`ConfigError::InUse`].
    InUse,
}

impl embedded_hal::i2c::Error for Error {
    fn kind(&self) -> ErrorKind {
        match self {
            Error::NoDevice => ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address),
            Error::Refused => ErrorKind::NoAcknowledge(NoAcknowledgeSource::Data),
            Error::ArbitrationLost => ErrorKind::ArbitrationLoss,
            Error::ClockStuck | Error::DataStuck => ErrorKind::Bus,
            Error::Timeout
            | Error::Address
            | Error::EmptyRead
            | Error::Incomplete
            | Error::InUse => ErrorKind::Other,
        }
    }
}

/// How a blocking transfer passes the time.
pub trait Wait {
    /// Returns at `until` in the time of `timer`, or when `bus` interrupts. May return earlier.
    fn wait(&mut self, bus: Bus, until: u64);
}

/// Waits in a loop. Needs no interrupt and no kernel, but no other thread of a lower priority runs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spin;

impl Wait for Spin {
    fn wait(&mut self, _bus: Bus, _until: u64) {}
}
