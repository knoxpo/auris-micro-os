//! One DRV8833 channel. Fast-decay PWM holds the other input low.
//! See TI DRV8833 Rev E, section 7.3.1.
#![no_std]
#![forbid(unsafe_code)]

use auris_actuator_core::{Brake, Drive, Error, Result, Reversible, Speed, Variable, capabilities};
use embedded_hal::{digital::InputPin, pwm::SetDutyCycle};

pub struct Controller<P: SetDutyCycle, I: InputPin> {
    in1: P,
    in2: P,
    fault: Option<I>,
    reversed: bool,
    speed: u8,
    running: bool,
}
impl<P: SetDutyCycle, I: InputPin> Controller<P, I> {
    pub const fn new(in1: P, in2: P, fault: Option<I>) -> Self {
        Self {
            in1,
            in2,
            fault,
            reversed: false,
            speed: 0,
            running: false,
        }
    }
    fn apply(&mut self, percent: u8, reverse: bool) -> Result<()> {
        self.check_fault()?;
        let (active, off) = if reverse {
            (&mut self.in2, &mut self.in1)
        } else {
            (&mut self.in1, &mut self.in2)
        };
        off.set_duty_cycle_fully_off().map_err(|_| Error::Io)?;
        active
            .set_duty_cycle_percent(percent)
            .map_err(|_| Error::Io)
    }
}
impl<P: SetDutyCycle, I: InputPin> Drive for Controller<P, I> {
    capabilities!(Speed, Reversible, Brake);
    fn check_fault(&mut self) -> Result<()> {
        auris_controller_io::check(&mut self.fault, false)
    }
    fn start(&mut self) -> Result<()> {
        self.apply(self.speed, self.reversed)?;
        self.running = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.running = false;
        self.in1
            .set_duty_cycle_fully_off()
            .and(self.in2.set_duty_cycle_fully_off())
            .map_err(|_| Error::Io)
    }
}
impl<P: SetDutyCycle, I: InputPin> Variable for Controller<P, I> {}
impl<P: SetDutyCycle, I: InputPin> Speed for Controller<P, I> {
    fn set_speed(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(Error::InvalidValue);
        }
        if self.running {
            self.apply(percent, self.reversed)?;
        }
        self.speed = percent;
        Ok(())
    }
}
impl<P: SetDutyCycle, I: InputPin> Reversible for Controller<P, I> {
    fn reverse(&mut self) -> Result<()> {
        if self.running {
            self.apply(self.speed, !self.reversed)?;
        }
        self.reversed = !self.reversed;
        Ok(())
    }
}
impl<P: SetDutyCycle, I: InputPin> Brake for Controller<P, I> {
    fn brake(&mut self) -> Result<()> {
        self.check_fault()?;
        // Set the active input first so the transition never requests reverse.
        let (active, inactive) = if self.reversed {
            (&mut self.in2, &mut self.in1)
        } else {
            (&mut self.in1, &mut self.in2)
        };
        active.set_duty_cycle_fully_on().map_err(|_| Error::Io)?;
        inactive.set_duty_cycle_fully_on().map_err(|_| Error::Io)?;
        self.running = false;
        Ok(())
    }
}
impl<P: SetDutyCycle, I: InputPin> Drop for Controller<P, I> {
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
    struct Pin(Cell<u16>);
    impl pwm::ErrorType for &Pin {
        type Error = pwm::ErrorKind;
    }
    impl SetDutyCycle for &Pin {
        fn max_duty_cycle(&self) -> u16 {
            100
        }
        fn set_duty_cycle(&mut self, value: u16) -> core::result::Result<(), Self::Error> {
            self.0.set(value);
            Ok(())
        }
    }
    impl digital::ErrorType for &Pin {
        type Error = digital::ErrorKind;
    }
    impl InputPin for &Pin {
        fn is_high(&mut self) -> core::result::Result<bool, Self::Error> {
            Ok(self.0.get() != 0)
        }
        fn is_low(&mut self) -> core::result::Result<bool, Self::Error> {
            Ok(self.0.get() == 0)
        }
    }

    #[test]
    fn two_channels_keep_their_own_state_and_stop_on_fault() {
        let [a, b, c, d, f] = [const { Pin(Cell::new(0)) }; 5];
        let mut pump = Controller::new(&a, &b, Some(&f));
        let mut fan = Controller::new(&c, &d, Some(&f));
        let state = || (a.0.get(), b.0.get(), c.0.get(), d.0.get());
        assert_eq!(pump.start(), Err(Error::Fault));
        f.0.set(1);
        pump.set_speed(28).unwrap();
        assert_eq!(state(), (0, 0, 0, 0));
        pump.start().unwrap();
        fan.start().unwrap();
        fan.set_speed(73).unwrap();
        assert_eq!(state(), (28, 0, 73, 0));
        pump.reverse().unwrap();
        assert_eq!(state(), (0, 28, 73, 0));
        fan.brake().unwrap();
        assert_eq!(state(), (0, 28, 100, 100));
        f.0.set(0);
        assert_eq!(pump.check_fault(), Err(Error::Fault));
        assert_eq!(fan.start(), Err(Error::Fault));
        pump.stop().unwrap();
        drop(fan);
        assert_eq!(state(), (0, 0, 0, 0));
    }
}
