//! The time of day, with the feature `clock`. `auris build` turns it on if `auris.toml` has `[services.clock]`.
//!
//! The device does not know the time by itself. Something that connects has to bring it, and then the device
//! goes on counting, also in sleep and through a restart. **Without power it is gone,** and [`now`] gives
//! `None` until the next connection.
//!
//! ```ignore
//! use auris::{ThreadCx, clock, println};
//!
//! auris::board!();
//!
//! fn show() {
//!     match clock::local() {
//!         Some(now) => println!("{:02}:{:02}", now.hour, now.minute),
//!         None => println!("--:--"),
//!     }
//! }
//!
//! /// Takes the time from `auris monitor` and `auris time set`. A program with the shell needs no such thread.
//! #[auris::thread(priority = 2, stack = clock::STACK)]
//! fn cable(cx: ThreadCx) -> ! {
//!     clock::over_cable(cx)
//! }
//! ```
//!
//! **Threads, waits and time limits do not use this time.** They count from the start, so setting it never
//! moves them.
//!
//! # A new kind of connection
//!
//! A driver for one calls [`offer`] once when the connection is up, and once a day while it stays up. That is
//! all. **It may do so only after the other side has proved who it is,** because a wrong time can switch a device
//! off.

pub use auris_clock::{
    BadZone, Change, Jump, Local, Refused, Source, TimeOfDay, Utc, Weekday, Zone,
};

use crate::{Duration, Instant};

/// What a source says.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    /// The time.
    pub utc: Utc,
    /// When that was right, so that waiting in a queue does not count.
    pub taken: Instant,
    /// How far off it can be.
    pub within: Duration,
    /// Who says it.
    pub source: Source,
}

/// How good the time is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// Who set it.
    pub source: Source,
    /// How long ago that was.
    pub ago: Duration,
    /// How far off it can be by now, as far as the device can know.
    pub within: Duration,
}

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
mod device;
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use device::*;
