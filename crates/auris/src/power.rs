//! The power service. It is on when `auris.toml` has `[services.power]`, and then the board module has
//! the field `power` and the function `enough_power`:
//!
//! ```ignore
//! let supply = board.power.measure(&cx);      // every few seconds, in one thread
//! if board::enough_power() { /* ... */ }      // anywhere, at once
//! ```
//!
//! Both also exist on mains, so one program fits both. Nothing here says how full a battery is, because
//! the voltage alone does not tell.

use auris_kernel::port;
use auris_power::Latest;
pub use auris_power::Level;

use crate::{
    ThreadCx,
    wiring::{AnalogError, Reading, Voltage, VoltageInput},
};

/// A device has one supply.
static LATEST: Latest = Latest::new();

/// Where the power comes from, and what is known about it.
///
/// There is no `Debug`, because one would show both variants, and so put the code for a battery into a
/// program on mains. `match` leaves it out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Mains,
    Battery {
        level: Level,
        /// If there is none, the level is [`Level::Unknown`].
        voltage: Result<Reading<Voltage>, AnalogError>,
    },
}

impl Supply {
    /// Whether there is enough power, for example for an update.
    pub fn is_enough(&self) -> bool {
        match self {
            Self::Mains => true,
            Self::Battery { level, .. } => *level == Level::Enough,
        }
    }
}

/// The service for `source = "battery"`.
#[derive(Debug)]
pub struct Battery {
    monitor: VoltageInput,
    rules: auris_power::Battery,
}

impl Battery {
    #[doc(hidden)]
    pub const fn new(monitor: VoltageInput, low_mv: u32, enough_mv: u32) -> Self {
        Self {
            monitor,
            rules: auris_power::Battery::new(low_mv, enough_mv),
        }
    }

    /// Measures the voltage and decides. Call it every few seconds: the first `Enough` takes 10 seconds
    /// of good readings, and any answer wears off after 30.
    pub fn measure(&mut self, cx: &ThreadCx) -> Supply {
        let voltage = self.monitor.measure(cx);
        let now = cx.now().as_micros();
        let millivolts = voltage.as_ref().ok().map(|r| r.value.millivolts);
        let level = self.rules.update(now, millivolts);
        LATEST.set(now, level);
        Supply::Battery { level, voltage }
    }

    #[doc(hidden)]
    pub fn is_enough() -> bool {
        LATEST.is_enough(port::now())
    }
}

/// The service for `source = "mains"`. There is always enough, and nothing to measure.
#[derive(Debug)]
pub struct Mains(());

impl Mains {
    #[doc(hidden)]
    #[expect(
        clippy::new_without_default,
        reason = "only the board module makes one"
    )]
    pub const fn new() -> Self {
        Self(())
    }

    pub fn measure(&mut self, _: &ThreadCx) -> Supply {
        Supply::Mains
    }

    #[doc(hidden)]
    pub const fn is_enough() -> bool {
        true
    }
}
