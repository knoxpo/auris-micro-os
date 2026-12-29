//! Direction signal and a PWM speed output. The PWM output is disabled before
//! changing direction. Observe any additional dead time required by your drive.
#![no_std]
#![forbid(unsafe_code)]

use auris_actuator_core::{Drive, Error, Result, Reversible, Speed, Variable, capabilities};
use embedded_hal::{digital::OutputPin, pwm::SetDutyCycle};

pub struct Controller<O: OutputPin, P: SetDutyCycle> {
    direction: O,
    output: P,
    speed: u8,
    reversed: bool,
    running: bool,
}
impl<O: OutputPin, P: SetDutyCycle> Controller<O, P> {
    pub const fn new(direction: O, output: P) -> Self {
        Self {
            direction,
            output,
            speed: 0,
            reversed: false,
            running: false,
        }
    }
}
impl<O: OutputPin, P: SetDutyCycle> Drive for Controller<O, P> {
    capabilities!(Speed, Reversible);
    fn start(&mut self) -> Result<()> {
        self.direction
            .set_state(self.reversed.into())
            .map_err(|_| Error::Io)?;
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
impl<O: OutputPin, P: SetDutyCycle> Variable for Controller<O, P> {}
impl<O: OutputPin, P: SetDutyCycle> Speed for Controller<O, P> {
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
impl<O: OutputPin, P: SetDutyCycle> Reversible for Controller<O, P> {
    fn reverse(&mut self) -> Result<()> {
        let running = self.running;
        if running {
            self.stop()?;
        }
        self.reversed = !self.reversed;
        if running {
            self.start()?;
        }
        Ok(())
    }
}
impl<O: OutputPin, P: SetDutyCycle> Drop for Controller<O, P> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;
    use embedded_hal::{digital, pwm};
    #[derive(Default)]
    struct Motor {
        reverse: Cell<bool>,
        speed: Cell<u16>,
    }
    impl pwm::ErrorType for &Motor {
        type Error = core::convert::Infallible;
    }
    impl SetDutyCycle for &Motor {
        fn max_duty_cycle(&self) -> u16 {
            100
        }
        fn set_duty_cycle(&mut self, value: u16) -> core::result::Result<(), Self::Error> {
            self.speed.set(value);
            Ok(())
        }
    }
    impl digital::ErrorType for &Motor {
        type Error = core::convert::Infallible;
    }
    impl OutputPin for &Motor {
        fn set_high(&mut self) -> core::result::Result<(), Self::Error> {
            assert_eq!(self.speed.get(), 0);
            self.reverse.set(true);
            Ok(())
        }
        fn set_low(&mut self) -> core::result::Result<(), Self::Error> {
            assert_eq!(self.speed.get(), 0);
            self.reverse.set(false);
            Ok(())
        }
    }
    #[test]
    fn reverse_disables_then_restores_duty() {
        let m = Motor::default();
        let mut controller = Controller::new(&m, &m);
        controller.set_speed(63).unwrap();
        controller.start().unwrap();
        assert!(!m.reverse.get());
        controller.reverse().unwrap();
        assert!(m.reverse.get());
        assert_eq!(m.speed.get(), 63);
        drop(controller);
        assert_eq!(m.speed.get(), 0);
    }
}
