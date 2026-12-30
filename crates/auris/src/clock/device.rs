//! What only works on a chip.

use auris_start_esp32::clock;
/// Only for the code that `board!` makes.
#[doc(hidden)]
pub use auris_start_esp32::clock::set_up as __set_up;
pub use auris_start_esp32::clock::{STACK, over_cable};

use super::{Change, Jump, Local, Reading, Refused, State, Utc, Zone};
use crate::{Duration, Instant};

/// The time now. `None` if nobody has set it since the power came on.
///
/// It can go back a little when it is corrected. To measure how long something takes, use `cx.now()`.
pub fn now() -> Option<Utc> {
    clock::now()
}

/// What a clock on the wall shows now. `None` if the time or the time zone is not known.
pub fn local() -> Option<Local> {
    Some(clock::zone()?.local(clock::now()?))
}

/// The time at another moment since this start, also one before the time was set. So a program can write down
/// `cx.now()` with its data, and turn that into a time later.
pub fn at(instant: Instant) -> Option<Utc> {
    clock::at(instant.as_micros())
}

/// Who set the time, and how far off it can be. `None` if nobody has set it.
pub fn state() -> Option<State> {
    let state = clock::state()?;
    Some(State {
        source: state.source,
        ago: Duration::from_millis(state.ago_ms),
        within: Duration::from_millis(state.within_ms),
    })
}

/// The last jump, if there was one since the last question. A jump is more than 2 seconds. The first setting is
/// none. Only one thread should ask, because the next one hears nothing any more.
pub fn changed() -> Option<Jump> {
    clock::changed()
}

/// The time zone, from `auris.toml` or [`set_zone`].
pub fn zone() -> Option<Zone> {
    clock::zone()
}

/// Sets another time zone, until the next start. A program that lets people choose one keeps the line in its
/// storage, and calls this at each start.
pub fn set_zone(zone: Zone) {
    clock::set_zone(Some(zone));
}

/// Offers the time to the device. It takes it if it had none, or if this one is better, and says what it did.
/// The log shows the first setting, each jump, and a time that does not count.
///
/// Whoever calls this has checked before that the source is who it says.
pub fn offer(reading: Reading) -> Result<Change, Refused> {
    clock::offer(clock::RawReading {
        utc: reading.utc,
        taken: reading.taken.as_micros(),
        within_ms: u32::try_from(reading.within.as_micros().div_ceil(1000)).unwrap_or(u32::MAX),
        source: reading.source,
    })
}
