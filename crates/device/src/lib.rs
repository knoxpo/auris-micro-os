//! One interface for each kind of device. A program for a light sensor or a light uses the traits here,
//! and works with every part whose driver has them. A driver implements them.
//!
//! Each class is a module with a module for each version, such as `light::v1`. A published version never
//! changes. A new ability is a new trait, and a class that has to change gets a `v2` beside `v1`. So:
//!
//! - Each method name is there once in the crate, or a part with two classes would not fit one program.
//! - No trait brings another one along. A program lists what it needs, such as `impl Light + Dim`.
//! - Each trait also works for `&mut T`, so a program can lend a device and use it again.
//! - What a method does after an error, and before the first call, is part of the trait.
#![no_std]
#![forbid(unsafe_code)]
// A program names no future of these, and a thread needs none that is `Send`.
#![allow(async_fn_in_trait)]

use core::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use embedded_hal::{digital, i2c, pwm, spi};

pub mod bit_output;
#[cfg(any(test, feature = "simulated"))]
pub mod check;
pub mod climate;
pub mod distance;
pub mod humidity;
pub mod light;
pub mod light_sensor;
#[cfg(any(test, feature = "simulated"))]
pub mod simulated;
pub mod temperature;
#[cfg(test)]
mod tests;

/// Microseconds since the start of the chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub u64);

/// Says what time it is. Every driver gets something with this trait and `DelayNs`.
pub trait Clock {
    fn now(&self) -> Time;
}

/// What a sensor measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Reading<T> {
    /// Its type has the unit, such as `Illuminance { millilux }`.
    pub value: T,
    /// When the driver got it. How old it may be is for the program to say.
    pub at: Time,
    pub quality: Quality,
}

impl<T> Reading<T> {
    /// For a driver.
    pub const fn new(value: T, at: Time, quality: Quality) -> Self {
        Self { value, at, quality }
    }
}

/// How far a value can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Quality {
    Good,
    /// The end of the range. The real value is there or above.
    AtLeast,
    /// Too little to tell from nothing. The real value is there or below.
    AtMost,
    /// Disturbed, not calibrated, or perhaps an old value.
    Uncertain,
}

/// Why a device did not do what it was told. It is the same for all drivers, so a program does not depend
/// on the part. Who needs the exact error of a bus uses the driver directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Nobody answers at its address: the part is missing or has no power.
    NoAnswer,
    /// The bus or the pin failed, or the part refused a byte.
    Bus,
    /// The part answers, but did not finish in time.
    Timeout,
    /// Another part answers in its place.
    WrongDevice,
    /// The answer arrived with a mistake in it.
    Damaged,
    /// The program did not start the continuous measurement, or it has ended it.
    NotStarted,
    /// The part says that its power is not enough.
    NoPower,
    /// The part lost its power for a moment, and with it the value.
    Restarted,
    /// The part measured and got no value.
    NoValue(Reason),
    /// The device cannot do this, such as change a light that it does not have.
    Unsupported,
    /// The part says that it is broken.
    Fault,
}

/// Why a part measured and got no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// Too little came back, such as light or sound: nothing there, or too far.
    WeakSignal,
    /// The answer does not fit one value, or only the maker knows what it means.
    Unclear,
    TooClose,
    TooFar,
}

impl Error {
    /// For a driver on an I2C bus.
    pub fn i2c(error: impl i2c::Error) -> Self {
        use i2c::{ErrorKind::NoAcknowledge, NoAcknowledgeSource::Data};
        match error.kind() {
            // It did answer to its address.
            NoAcknowledge(Data) => Self::Bus,
            NoAcknowledge(_) => Self::NoAnswer,
            _ => Self::Bus,
        }
    }

    /// For a driver on SPI, where nobody notices that a part is missing.
    pub fn spi(_: impl spi::Error) -> Self {
        Self::Bus
    }

    /// For a driver on a pin.
    pub fn pin(_: impl digital::Error) -> Self {
        Self::Bus
    }

    /// For a driver on a PWM output.
    pub fn pwm(_: impl pwm::Error) -> Self {
        Self::Bus
    }
}

/// Calls a device from a thread, such as `wait(lamp.turn(true))`. The bus and the clock of such a device
/// put the thread to sleep, so nothing is left to wait for afterwards. An async task uses `.await` instead.
///
/// # Panics
///
/// If something is left to wait for. A driver may wait only for the bus and the clock that it was given.
#[inline]
pub fn wait<F: Future>(call: F) -> F::Output {
    match pin!(call).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => panic!(
            "`wait` is only for a device of a thread. In an async task, use `.await`. If this is a thread, the driver waits for something else than its bus and its clock"
        ),
    }
}

/// Makes a bus or a clock that puts the thread to sleep fit a driver, which is async.
#[derive(Debug)]
pub struct InThread<T>(pub T);

impl<T: i2c::ErrorType> i2c::ErrorType for InThread<T> {
    type Error = T::Error;
}

impl<T: i2c::I2c> embedded_hal_async::i2c::I2c for InThread<T> {
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [i2c::Operation<'_>],
    ) -> Result<(), T::Error> {
        self.0.transaction(address, operations)
    }
}

impl<T: spi::ErrorType> spi::ErrorType for InThread<T> {
    type Error = T::Error;
}

impl<T: spi::SpiDevice> embedded_hal_async::spi::SpiDevice for InThread<T> {
    async fn transaction(
        &mut self,
        operations: &mut [spi::Operation<'_, u8>],
    ) -> Result<(), T::Error> {
        self.0.transaction(operations)
    }
}

impl<T: embedded_hal::delay::DelayNs> embedded_hal_async::delay::DelayNs for InThread<T> {
    async fn delay_ns(&mut self, ns: u32) {
        self.0.delay_ns(ns);
    }
}

impl<T: Clock> Clock for InThread<T> {
    fn now(&self) -> Time {
        self.0.now()
    }
}
