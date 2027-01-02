//! The sensor as `sensor.climate.v1`, `sensor.temperature.v1` and `sensor.humidity.v1`.

use auris_device::{
    Clock, Error as Common, Quality, Reading as Measured,
    climate::v1::{Climate, ClimateLimits, ClimateSensor},
    humidity::v1::{Humidity, HumidityLimits, HumiditySensor},
    temperature::v1::{Temperature, TemperatureLimits, TemperatureSensor},
};
use embedded_hal::{delay::DelayNs, i2c::I2c};

use crate::{Error, Sht3x};

const USUAL_MS: u32 = 17;
/// The ends of the numbers that it can send. It is made for a little less.
const LIMITS: ClimateLimits = ClimateLimits::new(
    TemperatureLimits::new(
        3,
        Temperature {
            millicelsius: -45_000,
        },
        Temperature {
            millicelsius: 130_000,
        },
        USUAL_MS,
    ),
    HumidityLimits::new(
        2,
        Humidity { millipercent: 0 },
        Humidity {
            millipercent: 100_000,
        },
        USUAL_MS,
    ),
    USUAL_MS,
);

/// The sensor together with a clock, for a program that takes any sensor of this kind.
///
/// It blocks its thread while it waits, so it is not for an async task.
pub struct WithClock<B, C> {
    sensor: Sht3x<B>,
    clock: C,
}

impl<B> Sht3x<B> {
    /// With it, the sensor provides `sensor.climate.v1`, `sensor.temperature.v1` and `sensor.humidity.v1`.
    pub const fn with_clock<C>(self, clock: C) -> WithClock<B, C> {
        WithClock {
            sensor: self,
            clock,
        }
    }
}

impl<B: I2c, C: Clock + DelayNs> ClimateSensor for WithClock<B, C> {
    fn climate_limits(&self) -> ClimateLimits {
        LIMITS
    }

    async fn measure_climate(&mut self) -> Result<Climate, Common> {
        let found = self.sensor.measure(&mut self.clock)?;
        let at = self.clock.now();
        let temperature = Temperature {
            millicelsius: found.millicelsius,
        };
        let humidity = Humidity {
            millipercent: found.millipercent,
        };
        let quality = if temperature <= LIMITS.temperature.least {
            Quality::AtMost
        } else if temperature >= LIMITS.temperature.most {
            Quality::AtLeast
        } else {
            Quality::Good
        };
        Ok(Climate {
            temperature: Measured::new(temperature, at, quality),
            humidity: Measured::new(humidity, at, Quality::Good),
        })
    }
}

impl<B: I2c, C: Clock + DelayNs> TemperatureSensor for WithClock<B, C> {
    fn temperature_limits(&self) -> TemperatureLimits {
        LIMITS.temperature
    }

    async fn measure_temperature(&mut self) -> Result<Measured<Temperature>, Common> {
        Ok(self.measure_climate().await?.temperature)
    }
}

impl<B: I2c, C: Clock + DelayNs> HumiditySensor for WithClock<B, C> {
    fn humidity_limits(&self) -> HumidityLimits {
        LIMITS.humidity
    }

    async fn measure_humidity(&mut self) -> Result<Measured<Humidity>, Common> {
        Ok(self.measure_climate().await?.humidity)
    }
}

impl<E: embedded_hal::i2c::Error> From<Error<E>> for Common {
    fn from(error: Error<E>) -> Self {
        match error {
            Error::Bus(error) => Self::i2c(error),
            Error::Checksum => Self::Damaged,
            Error::WrongAddress(_) => Self::Unsupported,
            Error::Driver(_) => Self::Fault,
        }
    }
}
