//! The first version of the distance sensor.
use crate::{Error, Reading};

/// How far away something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Distance {
    pub millimeters: u32,
}

/// What a distance sensor can measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DistanceLimits {
    /// The smallest step. It says nothing about how right a value is.
    pub step_millimeters: u32,
    /// The nearest that it can measure.
    pub least: Distance,
    /// The farthest that it can say. How far it really gets depends on what is there.
    pub most: Distance,
    /// About how long `measure_distance` takes if the part works. It is no promise, because the bus and other
    /// threads take time too.
    pub usual_ms: u32,
}

impl DistanceLimits {
    /// For a driver.
    pub const fn new(
        step_millimeters: u32,
        least: Distance,
        most: Distance,
        usual_ms: u32,
    ) -> Self {
        Self {
            step_millimeters,
            least,
            most,
            usual_ms,
        }
    }
}

/// `sensor.distance.v1`: measures the distance to what is in front of it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no distance sensor",
    label = "this program needs a distance sensor",
    note = "choose a driver that provides `sensor.distance.v1`"
)]
pub trait DistanceSensor {
    /// They stay the same for as long as the program runs.
    fn distance_limits(&self) -> DistanceLimits;

    /// Measures once, and gives a value from after this call. After an error, the next call starts from the
    /// beginning.
    ///
    /// If there is nothing, or it is too near or too far, that is the error `NoValue` with the reason, and never
    /// a number.
    async fn measure_distance(&mut self) -> Result<Reading<Distance>, Error>;
}

impl<T: DistanceSensor> DistanceSensor for &mut T {
    fn distance_limits(&self) -> DistanceLimits {
        (**self).distance_limits()
    }

    async fn measure_distance(&mut self) -> Result<Reading<Distance>, Error> {
        (**self).measure_distance().await
    }
}
