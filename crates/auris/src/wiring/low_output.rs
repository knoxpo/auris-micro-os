//! An output that is turned around. A test of tools/board has this file too, with a pretended `Output`.

use core::convert::Infallible;

use embedded_hal::digital::{ErrorType, OutputPin};

use super::Output;

/// An output for something that is on while its pin is low, so that the driver does not have to know it.
#[doc(hidden)]
#[derive(Debug)]
pub struct __LowOutput(pub Output);

impl ErrorType for __LowOutput {
    type Error = Infallible;
}

impl OutputPin for __LowOutput {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.0.set_high()
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.set_low()
    }
}
