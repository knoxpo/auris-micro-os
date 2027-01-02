//! The sensor as `sensor.distance.v1`.

use auris_device::{
    Clock, Error as Common, Quality, Reading, Reason as Why,
    distance::v1::{Distance as Value, DistanceLimits, DistanceSensor},
};
use embedded_hal::{delay::DelayNs, i2c::I2c};

use crate::{Error, FAR_MM, Reason, Vl53l0x};

/// The sensor together with a clock, for a program that takes any distance sensor.
///
/// It blocks its thread while it waits, so it is not for an async task.
pub struct WithClock<B, C> {
    sensor: Vl53l0x<B>,
    clock: C,
}

impl<B> Vl53l0x<B> {
    /// With it, the sensor provides `sensor.distance.v1`.
    pub const fn with_clock<C>(self, clock: C) -> WithClock<B, C> {
        WithClock {
            sensor: self,
            clock,
        }
    }
}

impl<B: I2c, C: Clock + DelayNs> DistanceSensor for WithClock<B, C> {
    fn distance_limits(&self) -> DistanceLimits {
        // The sensor says itself when something is too close, and the driver knows no number for it.
        let least = Value { millimeters: 0 };
        let most = Value {
            millimeters: FAR_MM as u32 - 1,
        };
        DistanceLimits::new(1, least, most, 40)
    }

    async fn measure_distance(&mut self) -> Result<Reading<Value>, Common> {
        let found = self.sensor.measure(&mut self.clock)?;
        let value = Value {
            millimeters: found.millimeters.into(),
        };
        Ok(Reading::new(value, self.clock.now(), Quality::Good))
    }
}

impl<E: embedded_hal::i2c::Error> From<Error<E>> for Common {
    fn from(error: Error<E>) -> Self {
        match error {
            Error::Bus(error) => Self::i2c(error),
            Error::WrongModel(_) => Self::WrongDevice,
            Error::NotReady | Error::NoDistance(Reason::Fault) => Self::Fault,
            Error::Timeout => Self::Timeout,
            Error::NoDistance(Reason::WeakSignal) => Self::NoValue(Why::WeakSignal),
            Error::NoDistance(Reason::Unclear | Reason::Other(_)) => Self::NoValue(Why::Unclear),
            Error::NoDistance(Reason::TooClose) => Self::NoValue(Why::TooClose),
            Error::NoDistance(Reason::TooFar) => Self::NoValue(Why::TooFar),
        }
    }
}
