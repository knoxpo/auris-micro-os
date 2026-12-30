//! The time of day: who may set it, how far off it can be by now, what a jump means, and time zones.
//!
//! [`Clock`] holds the rules. It knows no chip, no radio and no thread: the caller brings the two clocks that
//! go on by themselves, and memory that survives sleep. A connection knows only [`Reading`]. So a new kind of
//! connection changes nothing here.
//!
//! Threads and their waits do not use this time, so setting it never moves them.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod cable;
mod daily;
mod mark;
mod rules;
mod schedule;
mod show;
#[cfg(test)]
mod tests;
mod utc;
mod zone;

pub use cable::{ANSWER, Answer, MAX_ANSWER, REFUSED, REQUEST, What, request, requested};
pub use daily::{Daily, Night};
pub use mark::{OPEN, is_in_image};
pub use rules::{Change, Clock, Jump, LEN, MARK, Moment, Reading, Refused, Source, State};
pub use schedule::{Due, MOST_TIMES, SCHEDULE_LEN, Schedule, TimeOfDay, Times};
pub use show::show;
pub use utc::{Local, Utc, Weekday};
pub use zone::{BadZone, Zone};
