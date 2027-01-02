//! The first version of the temperature sensor.
use crate::{Error, Reading};

/// How warm it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Temperature {
    /// Thousandths of a degree Celsius. 21,500 is 21.5 degrees.
    pub millicelsius: i32,
}

/// What a temperature sensor can measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TemperatureLimits {
    /// The smallest step, in thousandths of a degree. It says nothing about how right a value is.
    pub step_millicelsius: u32,
    /// The cold end of the range.
    pub least: Temperature,
    /// The warm end of the range.
    pub most: Temperature,
    /// About how long `measure_temperature` takes if the part works. It is no promise, because the bus and other
    /// threads take time too.
    pub usual_ms: u32,
}

impl TemperatureLimits {
    /// For a driver.
    pub const fn new(
        step_millicelsius: u32,
        least: Temperature,
        most: Temperature,
        usual_ms: u32,
    ) -> Self {
        Self {
            step_millicelsius,
            least,
            most,
            usual_ms,
        }
    }
}

/// `sensor.temperature.v1`: measures the temperature.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no temperature sensor",
    label = "this program needs a temperature sensor",
    note = "choose a driver that provides `sensor.temperature.v1`"
)]
pub trait TemperatureSensor {
    /// They stay the same for as long as the program runs.
    fn temperature_limits(&self) -> TemperatureLimits;

    /// Measures once, and gives a value from after this call. After an error, the next call starts from the
    /// beginning.
    ///
    /// At the cold end of the range it is `AtMost`, and at the warm end `AtLeast`.
    async fn measure_temperature(&mut self) -> Result<Reading<Temperature>, Error>;
}

impl<T: TemperatureSensor> TemperatureSensor for &mut T {
    fn temperature_limits(&self) -> TemperatureLimits {
        (**self).temperature_limits()
    }

    async fn measure_temperature(&mut self) -> Result<Reading<Temperature>, Error> {
        (**self).measure_temperature().await
    }
}
