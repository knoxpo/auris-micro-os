//! The first version of the humidity sensor.
use crate::{Error, Reading};

/// How much water is in the air, compared with the most that air of this temperature can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Humidity {
    /// Thousandths of a percent of relative humidity. 45,000 is 45 %.
    pub millipercent: u32,
}

/// What a humidity sensor can measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct HumidityLimits {
    /// The smallest step, in thousandths of a percent. It says nothing about how right a value is.
    pub step_millipercent: u32,
    /// The dry end of the range.
    pub least: Humidity,
    /// The humid end of the range.
    pub most: Humidity,
    /// About how long `measure_humidity` takes if the part works. It is no promise, because the bus and other
    /// threads take time too.
    pub usual_ms: u32,
}

impl HumidityLimits {
    /// For a driver.
    pub const fn new(
        step_millipercent: u32,
        least: Humidity,
        most: Humidity,
        usual_ms: u32,
    ) -> Self {
        Self {
            step_millipercent,
            least,
            most,
            usual_ms,
        }
    }
}

/// `sensor.humidity.v1`: measures the relative humidity.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no humidity sensor",
    label = "this program needs a humidity sensor",
    note = "choose a driver that provides `sensor.humidity.v1`"
)]
pub trait HumiditySensor {
    /// They stay the same for as long as the program runs.
    fn humidity_limits(&self) -> HumidityLimits;

    /// Measures once, and gives a value from after this call. After an error, the next call starts from the
    /// beginning.
    ///
    /// The ends of the range are values like all others, because air can be as dry and as humid as that.
    async fn measure_humidity(&mut self) -> Result<Reading<Humidity>, Error>;
}

impl<T: HumiditySensor> HumiditySensor for &mut T {
    fn humidity_limits(&self) -> HumidityLimits {
        (**self).humidity_limits()
    }

    async fn measure_humidity(&mut self) -> Result<Reading<Humidity>, Error> {
        (**self).measure_humidity().await
    }
}
