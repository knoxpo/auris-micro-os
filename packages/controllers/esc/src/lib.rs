//! Unidirectional, positive-pulse ESC. Match the pulse endpoints and the
//! startup sequence to the ESC before use. This driver does not arm at boot.
#![no_std]
#![forbid(unsafe_code)]

use auris_actuator_core::{Drive, Error, Result, Speed, Variable, capabilities};
use auris_controller_io::Pulse;
use embedded_hal::pwm::SetDutyCycle;

pub struct Controller<P: SetDutyCycle> {
    pulse: Pulse<P>,
    speed: u8,
    running: bool,
}
impl<P: SetDutyCycle> Controller<P> {
    pub const fn new(output: P, frequency_hz: u32) -> Self {
        Self {
            pulse: Pulse::new(output, frequency_hz),
            speed: 0,
            running: false,
        }
    }
    /// Pulse widths for stopped and full command. Does not calibrate the ESC itself.
    pub fn calibrate(&mut self, stopped_us: u16, full_us: u16) -> Result<()> {
        if self.running {
            return Err(Error::Busy);
        }
        self.pulse
            .calibrate(stopped_us, stopped_us.midpoint(full_us), full_us)
    }
}
impl<P: SetDutyCycle> Drive for Controller<P> {
    capabilities!(Speed);
    fn start(&mut self) -> Result<()> {
        self.pulse.apply(i16::from(self.speed), 100, true)?;
        self.running = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        if self.running {
            self.pulse.apply(0, 100, true)?;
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
        if self.running {
            self.pulse.apply(i16::from(percent), 100, true)?;
        }
        self.speed = percent;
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
    fn esc_uses_minimum_at_stop_and_suppresses_pulses_before_first_start() {
        let pin = Pin::default();
        let mut c = Controller::new(&pin, 50);
        c.calibrate(1040, 1960).unwrap();
        c.stop().unwrap();
        assert_eq!(pin.0.get(), 0);
        c.start().unwrap();
        assert_eq!(pin.0.get(), 1040);
        c.set_speed(50).unwrap();
        assert_eq!(pin.0.get(), 1500);
        c.stop().unwrap();
        assert_eq!(pin.0.get(), 1040);
        drop(c);
        assert_eq!(pin.0.get(), 0);
    }
}
