//! The sensor as `sensor.temperature.v1`.

use auris_device::{
    Clock, Error as Common, Quality, Reading,
    temperature::v1::{Temperature as Value, TemperatureLimits, TemperatureSensor},
};
use auris_one_wire::Bus;
use embedded_hal::delay::DelayNs;

use crate::{BusError, Ds18b20, Error, HIGHEST, LOWEST, millicelsius};

const LEAST: Value = Value {
    millicelsius: -55_000,
};
const MOST: Value = Value {
    millicelsius: 125_000,
};

/// The sensor together with a clock, for a program that takes any temperature sensor.
///
/// It blocks its thread while it waits, so it is not for an async task.
pub struct WithClock<B, C> {
    sensor: Ds18b20<B>,
    clock: C,
}

impl<B> Ds18b20<B> {
    /// With it, the sensor provides `sensor.temperature.v1`.
    pub const fn with_clock<C>(self, clock: C) -> WithClock<B, C> {
        WithClock {
            sensor: self,
            clock,
        }
    }
}

/// What every DS18B20 can measure.
pub const LIMITS: TemperatureLimits = TemperatureLimits::new(63, LEAST, MOST, 750);

impl<B: Bus, C: Clock + DelayNs> TemperatureSensor for WithClock<B, C> {
    fn temperature_limits(&self) -> TemperatureLimits {
        LIMITS
    }

    async fn measure_temperature(&mut self) -> Result<Reading<Value>, Common> {
        let raw = self.sensor.sixteenths(&mut self.clock)?;
        // A little beyond its range, a hot sensor is still a sensor and not another part.
        let (value, quality) = match raw {
            ..=LOWEST => (LEAST, Quality::AtMost),
            HIGHEST.. => (MOST, Quality::AtLeast),
            _ => (
                Value {
                    millicelsius: millicelsius(raw),
                },
                Quality::Good,
            ),
        };
        Ok(Reading::new(value, self.clock.now(), quality))
    }
}

impl From<Error> for Common {
    fn from(error: Error) -> Self {
        match error {
            Error::Bus(BusError::NoDevice) => Self::NoAnswer,
            Error::Bus(BusError::Checksum) => Self::Damaged,
            Error::Bus(BusError::Shorted | BusError::Disturbed | BusError::Stuck) => Self::Bus,
            Error::WrongDevice => Self::WrongDevice,
            Error::NoPower => Self::NoPower,
            Error::Timeout => Self::Timeout,
            Error::Restarted => Self::Restarted,
        }
    }
}
