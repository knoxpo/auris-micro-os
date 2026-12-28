//! The types of the board module for PWM outputs.

use core::convert::Infallible;

use auris_start_esp32::{io::pwm::Pwm, wiring::Pin};
use embedded_hal::pwm::{ErrorType, SetDutyCycle};

/// An output that is on for a part of each period, such as for a fan, a servo or the brightness of a
/// light. Use it with the trait `SetDutyCycle` of `embedded-hal`:
///
/// ```ignore
/// use auris::embedded_hal::pwm::SetDutyCycle;
///
/// board.fan.set_duty_cycle_percent(40)?;
/// ```
///
/// It is off at first, once the program drops it, and after a panic. A new duty counts from the next
/// period on, except for 0, which is off at once. More than the maximum is the maximum, and that is on
/// all the time.
///
/// If the program hangs, the output goes on. Nothing here makes it safe to connect something that can
/// hurt somebody: a heater or a motor needs a protection of its own.
#[derive(Debug)]
pub struct PwmOutput(Pwm);

impl PwmOutput {
    /// `output` and `timer` are those of the chip.
    #[doc(hidden)]
    pub fn new(pin: Pin, output: u8, timer: u8, frequency_hz: u32, active_low: bool) -> Self {
        Self(Pwm::new(pin, output, timer, frequency_hz, active_low))
    }

    /// The real frequency, in thousandths of 1 Hz. It is at most 0.2 % beside the one in the board
    /// file, as far as the crystal of the board is right.
    pub const fn frequency_millihertz(&self) -> u32 {
        self.0.timing().millihertz()
    }
}

impl ErrorType for PwmOutput {
    type Error = Infallible;
}

impl SetDutyCycle for PwmOutput {
    fn max_duty_cycle(&self) -> u16 {
        self.0.max_duty_cycle()
    }

    fn set_duty_cycle(&mut self, duty: u16) -> Result<(), Infallible> {
        self.0.set_duty_cycle(duty)
    }
}
