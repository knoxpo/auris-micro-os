//! RC servo. Angle selects positional operation. Speed selects continuous
//! rotation, with reverse changing its sign and zero corresponding to neutral.
#![no_std]
#![forbid(unsafe_code)]

use auris_actuator_core::{Drive, Error, Result, Reversible, Servo, Speed, Variable, capabilities};
use auris_controller_io::Pulse;
use embedded_hal::pwm::SetDutyCycle;

pub struct Controller<P: SetDutyCycle> {
    pulse: Pulse<P>,
    reverse: bool,
    running: bool,
    angle: Option<u16>,
    speed: u8,
}

impl<P: SetDutyCycle> Controller<P> {
    pub const fn new(output: P, frequency_hz: u32) -> Self {
        Self {
            pulse: Pulse::new(output, frequency_hz),
            reverse: false,
            running: false,
            angle: None,
            speed: 0,
        }
    }
    pub fn calibrate(&mut self, low_us: u16, center_us: u16, high_us: u16) -> Result<()> {
        if self.running {
            return Err(Error::Busy);
        }
        self.pulse.calibrate(low_us, center_us, high_us)
    }
    fn apply(&mut self) -> Result<()> {
        match self.angle {
            Some(angle) => self.pulse.apply(angle as i16 - 90, 90, false),
            None => {
                let speed = i16::from(self.speed);
                self.pulse
                    .apply(if self.reverse { -speed } else { speed }, 100, false)
            }
        }
    }
}
impl<P: SetDutyCycle> Drive for Controller<P> {
    capabilities!(Servo, Speed, Reversible);
    const RESETS_SPEED_ON_STOP: bool = true;
    fn start(&mut self) -> Result<()> {
        // A failed write may have reached the output. Allow stop to restore neutral.
        self.running = true;
        self.apply()
    }
    fn stop(&mut self) -> Result<()> {
        if self.running {
            if self.angle.is_some() {
                self.pulse.disable()?;
            } else {
                self.pulse.apply(0, 100, false)?;
            }
        }
        self.running = false;
        self.speed = 0;
        Ok(())
    }
}
impl<P: SetDutyCycle> Variable for Controller<P> {}
impl<P: SetDutyCycle> Speed for Controller<P> {
    fn set_speed(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(Error::InvalidValue);
        }
        self.angle = None;
        self.speed = percent;
        if self.running {
            self.apply()?;
        }
        Ok(())
    }
}
impl<P: SetDutyCycle> Reversible for Controller<P> {
    fn reverse(&mut self) -> Result<()> {
        if self.angle.is_some() {
            return Err(Error::Unsupported);
        }
        self.reverse = !self.reverse;
        if self.running {
            self.apply()?;
        }
        Ok(())
    }
}
impl<P: SetDutyCycle> Servo for Controller<P> {
    fn set_angle(&mut self, degrees: u16) -> Result<()> {
        if degrees > 180 {
            return Err(Error::InvalidValue);
        }
        self.angle = Some(degrees);
        if self.running {
            self.apply()?;
        }
        Ok(())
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
    fn sdk_clears_continuous_speed_after_stop_or_position_selection() {
        use auris_actuator_core::{Command, Motion};
        let pin = Pin::default();
        let mut motion = Motion::new(Controller::new(&pin, 50));
        motion.execute(Command::SetSpeed(50)).unwrap();
        motion.execute(Command::Start).unwrap();
        motion.stop().unwrap();
        assert_eq!(motion.status().speed_percent, Some(0));
        motion.execute(Command::Start).unwrap();
        assert_eq!(pin.0.get(), 1500);
        motion.execute(Command::SetSpeed(50)).unwrap();
        motion.execute(Command::SetAngle(45)).unwrap();
        assert_eq!(motion.status().speed_percent, None);
        assert_eq!(pin.0.get(), 1250);
    }

    #[test]
    fn positional_and_continuous_commands() {
        let pin = Pin::default();
        let mut c = Controller::new(&pin, 50);
        c.set_angle(180).unwrap();
        assert_eq!(pin.0.get(), 0);
        c.start().unwrap();
        assert_eq!(pin.0.get(), 2000);
        assert_eq!(c.set_angle(181), Err(Error::InvalidValue));
        c.set_angle(90).unwrap();
        assert_eq!(pin.0.get(), 1500);
        c.stop().unwrap();
        assert_eq!(pin.0.get(), 0);
        c.set_speed(50).unwrap();
        c.start().unwrap();
        assert_eq!(pin.0.get(), 1750);
        c.reverse().unwrap();
        assert_eq!(pin.0.get(), 1250);
        c.stop().unwrap();
        assert_eq!(pin.0.get(), 1500);
    }
}
