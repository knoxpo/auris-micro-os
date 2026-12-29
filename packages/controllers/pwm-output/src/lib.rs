//! One-way PWM control. A speed command sets output duty, not measured RPM.
#![no_std]
#![forbid(unsafe_code)]

use auris_actuator_core::{Drive, Error, Result, Speed, Variable, capabilities};
use embedded_hal::pwm::SetDutyCycle;

pub struct Controller<P: SetDutyCycle> {
    output: P,
    speed: u8,
    running: bool,
}

impl<P: SetDutyCycle> Controller<P> {
    /// Take an output already configured at zero duty.
    pub const fn new(output: P) -> Self {
        Self {
            output,
            speed: 0,
            running: false,
        }
    }
}
impl<P: SetDutyCycle> Drive for Controller<P> {
    capabilities!(Speed);
    fn start(&mut self) -> Result<()> {
        self.output
            .set_duty_cycle_percent(self.speed)
            .map_err(|_| Error::Io)?;
        self.running = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.running = false;
        self.output
            .set_duty_cycle_fully_off()
            .map_err(|_| Error::Io)
    }
}
impl<P: SetDutyCycle> Variable for Controller<P> {}
impl<P: SetDutyCycle> Speed for Controller<P> {
    fn set_speed(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(Error::InvalidValue);
        }
        if self.running {
            self.output
                .set_duty_cycle_percent(percent)
                .map_err(|_| Error::Io)?;
        }
        self.speed = percent;
        Ok(())
    }
}
impl<P: SetDutyCycle> Drop for Controller<P> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    #[derive(Default)]
    struct Pin(Cell<u16>);
    impl embedded_hal::pwm::ErrorType for &Pin {
        type Error = core::convert::Infallible;
    }
    impl SetDutyCycle for &Pin {
        fn max_duty_cycle(&self) -> u16 {
            20000
        }
        fn set_duty_cycle(&mut self, value: u16) -> core::result::Result<(), Self::Error> {
            self.0.set(value);
            Ok(())
        }
    }
    #[test]
    fn remembers_duty_while_stopped() {
        let pin = Pin::default();
        let mut c = Controller::new(&pin);
        c.set_speed(10).unwrap();
        assert_eq!(pin.0.get(), 0);
        c.start().unwrap();
        assert_eq!(pin.0.get(), 2000);
        assert_eq!(c.set_speed(110), Err(Error::InvalidValue));
        assert_eq!(pin.0.get(), 2000);
        drop(c);
        assert_eq!(pin.0.get(), 0);
    }
}
