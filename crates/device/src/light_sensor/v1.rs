//! The first version of the light sensor.
use crate::{Error, Reading};

/// How much light falls on the sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Illuminance {
    /// Thousandths of a lux. A lit room has some 300 lx.
    pub millilux: u32,
}

/// What a light sensor can measure, with the settings that it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LightLimits {
    /// The smallest step there is, not that of every value.
    pub finest: Illuminance,
    /// The end of the range.
    pub most: Illuminance,
    /// About how long `measure_light` takes. A driver gives the longest time that it waits, so most values
    /// come no later. It is no promise, because the bus and other threads take time too.
    pub usual_ms: u32,
}

impl LightLimits {
    /// For a driver.
    pub const fn new(finest: Illuminance, most: Illuminance, usual_ms: u32) -> Self {
        Self {
            finest,
            most,
            usual_ms,
        }
    }
}

/// `sensor.light.v1`: measures light.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no light sensor",
    label = "this program needs a light sensor",
    note = "choose a driver that provides `sensor.light.v1`"
)]
pub trait LightSensor {
    /// They stay the same for as long as the program runs.
    fn light_limits(&self) -> LightLimits;

    /// Measures once, and gives a value from after this call. It ends a continuous measurement, also if
    /// it fails. After an error, the next call starts from the beginning.
    ///
    /// Too bright is `AtLeast` with the end of the range. Too dark to tell from full darkness is `AtMost`,
    /// and never 0 lx.
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error>;
}

/// `sensor.light.continuous.v1`: measures light again and again.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot measure light continuously",
    label = "this program needs a continuous measurement",
    note = "choose a driver that provides `sensor.light.continuous.v1`"
)]
pub trait ContinuousLight {
    /// Starts measuring, or starts anew. After an error, `next_light` tries it again.
    async fn start_light(&mut self) -> Result<(), Error>;

    /// Waits until there is a value that nobody had yet. After an error, the next call starts the part
    /// again. `NotStarted` comes only before `start_light`, and after `stop_light` or `measure_light`.
    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error>;

    /// Ends it. After an error the part may go on, but `next_light` still says `NotStarted`.
    async fn stop_light(&mut self) -> Result<(), Error>;
}

impl<T: LightSensor> LightSensor for &mut T {
    fn light_limits(&self) -> LightLimits {
        (**self).light_limits()
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        (**self).measure_light().await
    }
}

impl<T: ContinuousLight> ContinuousLight for &mut T {
    async fn start_light(&mut self) -> Result<(), Error> {
        (**self).start_light().await
    }

    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        (**self).next_light().await
    }

    async fn stop_light(&mut self) -> Result<(), Error> {
        (**self).stop_light().await
    }
}
