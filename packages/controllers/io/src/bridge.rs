use auris_actuator_core::{Brake, Drive, Error, Result, Reversible, Speed, capabilities};
use embedded_hal::{
    digital::{InputPin, OutputPin},
    pwm::SetDutyCycle,
};

/// One channel with independent PWM and two polarity inputs. A low PWM
/// disables the L298N but brakes the TB6612FNG, so coast sequences differ.
pub struct Bridge<O: OutputPin, P: SetDutyCycle, I: InputPin, const LOW_BRAKES: bool> {
    in1: O,
    in2: O,
    enable: P,
    standby: Option<O>,
    fault: Option<I>,
    speed: u8,
    reverse: bool,
    running: bool,
}

impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> Bridge<O, P, I, B> {
    pub const fn new(in1: O, in2: O, enable: P, standby: Option<O>, fault: Option<I>) -> Self {
        Self {
            in1,
            in2,
            enable,
            standby,
            fault,
            speed: 0,
            reverse: false,
            running: false,
        }
    }

    fn outputs(&mut self, a: bool, b: bool, duty: u8) -> Result<()> {
        self.check_fault()?;
        self.enable
            .set_duty_cycle_fully_off()
            .map_err(|_| Error::Io)?;
        self.in1.set_state(a.into()).map_err(|_| Error::Io)?;
        self.in2.set_state(b.into()).map_err(|_| Error::Io)?;
        if let Some(awake) = &mut self.standby {
            awake.set_high().map_err(|_| Error::Io)?;
        }
        self.enable
            .set_duty_cycle_percent(duty)
            .map_err(|_| Error::Io)
    }
}
impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> Drive for Bridge<O, P, I, B> {
    capabilities!(Speed, Reversible, Brake);
    fn check_fault(&mut self) -> Result<()> {
        super::check(&mut self.fault, false)
    }
    fn start(&mut self) -> Result<()> {
        self.outputs(!self.reverse, self.reverse, self.speed)?;
        self.running = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.running = false;
        let mut off = self
            .enable
            .set_duty_cycle_fully_off()
            .map_err(|_| Error::Io);
        if let Some(awake) = &mut self.standby {
            off = off.and(awake.set_low().map_err(|_| Error::Io));
        }
        off.and(self.in1.set_low().map_err(|_| Error::Io))
            .and(self.in2.set_low().map_err(|_| Error::Io))?;
        if B && self.standby.is_none() {
            // TB6612FNG: both inputs low with PWM high is high impedance.
            self.enable
                .set_duty_cycle_fully_on()
                .map_err(|_| Error::Io)?;
        }
        Ok(())
    }
}
impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> Speed for Bridge<O, P, I, B> {
    fn set_speed(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(Error::InvalidValue);
        }
        if self.running {
            self.check_fault()?;
            self.enable
                .set_duty_cycle_percent(percent)
                .map_err(|_| Error::Io)?;
        }
        self.speed = percent;
        Ok(())
    }
}
impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> Reversible for Bridge<O, P, I, B> {
    fn reverse(&mut self) -> Result<()> {
        if self.running {
            self.outputs(self.reverse, !self.reverse, self.speed)?;
        }
        self.reverse = !self.reverse;
        Ok(())
    }
}
impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> Brake for Bridge<O, P, I, B> {
    fn brake(&mut self) -> Result<()> {
        self.outputs(true, true, 100)?;
        self.running = false;
        Ok(())
    }
}
impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> Drop for Bridge<O, P, I, B> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
impl<O: OutputPin, P: SetDutyCycle, I: InputPin, const B: bool> auris_actuator_core::Variable
    for Bridge<O, P, I, B>
{
}
