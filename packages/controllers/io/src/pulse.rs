use auris_actuator_core::{Error, Result};
use embedded_hal::pwm::SetDutyCycle;

/// Standard positive RC pulses. Widths are in microseconds, frequency in Hz.
/// This layer only translates width into duty, without arming the device.
pub struct Pulse<P: SetDutyCycle> {
    pin: P,
    hz: u32,
    low: u16,
    high: u16,
    center: u16,
}

impl<P: SetDutyCycle> Pulse<P> {
    pub const fn new(pin: P, hz: u32) -> Self {
        Self {
            pin,
            hz,
            low: 1000,
            center: 1500,
            high: 2000,
        }
    }
    pub fn calibrate(&mut self, low: u16, center: u16, high: u16) -> Result<()> {
        if !(0 < low
            && low < center
            && center < high
            && self.hz > 0
            && u64::from(high) * u64::from(self.hz) < 1_000_000)
        {
            return Err(Error::InvalidValue);
        }
        self.low = low;
        self.high = high;
        self.center = center;
        Ok(())
    }

    /// Signed normalized travel in the range -span..=span, or 0..=span
    /// for a unidirectional ESC.
    pub fn apply(&mut self, position: i16, span: u16, unidirectional: bool) -> Result<()> {
        if span == 0 || position.unsigned_abs() > span || (unidirectional && position < 0) {
            return Err(Error::InvalidValue);
        }
        let value = u32::from(position.unsigned_abs());
        let span = u32::from(span);
        let (from, to) = match (unidirectional, position < 0) {
            (true, _) => (self.low, self.high),
            (_, true) => (self.center, self.low),
            _ => (self.center, self.high),
        };
        let width = (u32::from(from) * (span - value) + u32::from(to) * value + span / 2) / span;
        if self.hz == 0 || u64::from(self.high) * u64::from(self.hz) >= 1_000_000 {
            return Err(Error::InvalidValue);
        }
        let max = u64::from(self.pin.max_duty_cycle());
        let duty = (u64::from(width) * u64::from(self.hz) * max + 500_000) / 1_000_000;
        if duty == 0 || duty >= max {
            return Err(Error::InvalidValue);
        }
        self.pin.set_duty_cycle(duty as u16).map_err(|_| Error::Io)
    }
    pub fn disable(&mut self) -> Result<()> {
        self.pin.set_duty_cycle_fully_off().map_err(|_| Error::Io)
    }
}
impl<P: SetDutyCycle> Drop for Pulse<P> {
    fn drop(&mut self) {
        let _ = self.disable();
    }
}
