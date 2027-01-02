//! The first version of the climate sensor.
use crate::{Error, Reading};
use crate::{
    humidity::v1::{Humidity, HumidityLimits},
    temperature::v1::{Temperature, TemperatureLimits},
};

/// Both values are from one measurement, so their time is the same. Each has its own quality.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Climate {
    pub temperature: Reading<Temperature>,
    pub humidity: Reading<Humidity>,
}

/// What a climate sensor can measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClimateLimits {
    pub temperature: TemperatureLimits,
    pub humidity: HumidityLimits,
    /// About how long `measure_climate` takes if the part works. It is no promise, because the bus and other
    /// threads take time too.
    pub usual_ms: u32,
}

impl ClimateLimits {
    /// For a driver.
    pub const fn new(
        temperature: TemperatureLimits,
        humidity: HumidityLimits,
        usual_ms: u32,
    ) -> Self {
        Self {
            temperature,
            humidity,
            usual_ms,
        }
    }
}

/// `sensor.climate.v1`: measures temperature and humidity at once.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not measure temperature and humidity at once",
    label = "this program needs both values of one moment",
    note = "choose a driver that provides `sensor.climate.v1`"
)]
pub trait ClimateSensor {
    /// They stay the same for as long as the program runs.
    fn climate_limits(&self) -> ClimateLimits;

    /// Measures once, and gives a value from after this call. After an error, the next call starts from the
    /// beginning.
    ///
    /// The qualities are those of `sensor.temperature.v1` and `sensor.humidity.v1`.
    async fn measure_climate(&mut self) -> Result<Climate, Error>;
}

impl<T: ClimateSensor> ClimateSensor for &mut T {
    fn climate_limits(&self) -> ClimateLimits {
        (**self).climate_limits()
    }

    async fn measure_climate(&mut self) -> Result<Climate, Error> {
        (**self).measure_climate().await
    }
}
