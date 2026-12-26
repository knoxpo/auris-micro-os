//! Pins that can only do what they are wired for, with the traits of `embedded-hal`. The board
//! module makes them, and has checked the pin numbers before.

use core::convert::Infallible;

use embedded_hal::digital::{ErrorType, InputPin, OutputPin};

use crate::pin::{Pin, Pull};

/// For numbers that the board check accepted. In a constant, a wrong one does not compile.
///
/// # Panics
/// If programs cannot use this pin.
pub const fn pin(number: u8) -> Pin {
    match Pin::new(number) {
        Some(pin) => pin,
        None => panic!("programs cannot use this pin"),
    }
}

/// An input. It has no way to drive the pin.
#[derive(Debug)]
pub struct Input(Pin);

impl Input {
    /// Sets up the pin.
    ///
    /// # Panics
    /// If a pin should pull that cannot.
    pub fn new(pin: Pin, pull: Pull) -> Self {
        pin.input(pull);
        Self(pin)
    }
}

impl ErrorType for Input {
    type Error = Infallible;
}

impl InputPin for Input {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.0.read())
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(!self.0.read())
    }
}

/// An output.
#[derive(Debug)]
pub struct Output(Pin);

impl Output {
    /// Sets up the pin, which has this level from the start.
    ///
    /// # Panics
    /// If the pin is only an input.
    pub fn new(pin: Pin, high: bool) -> Self {
        pin.output(high);
        Self(pin)
    }
}

impl ErrorType for Output {
    type Error = Infallible;
}

impl OutputPin for Output {
    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.set(true);
        Ok(())
    }

    fn set_low(&mut self) -> Result<(), Infallible> {
        self.0.set(false);
        Ok(())
    }
}
