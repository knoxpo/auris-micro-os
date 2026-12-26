//! Time is a 64-bit count of microseconds since reset, which does not wrap in practice.

use core::ops::{Add, AddAssign, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Duration(u64);

impl Duration {
    pub const fn from_micros(us: u64) -> Self {
        Self(us)
    }
    pub const fn from_millis(ms: u64) -> Self {
        Self(ms * 1000)
    }
    pub const fn as_micros(self) -> u64 {
        self.0
    }
}

impl Instant {
    pub const fn from_micros(us: u64) -> Self {
        Self(us)
    }
    pub const fn as_micros(self) -> u64 {
        self.0
    }
}

impl Add<Duration> for Instant {
    type Output = Instant;
    fn add(self, d: Duration) -> Instant {
        Instant(self.0.saturating_add(d.0))
    }
}

impl AddAssign<Duration> for Instant {
    fn add_assign(&mut self, d: Duration) {
        *self = *self + d;
    }
}

impl Sub for Instant {
    type Output = Duration;
    /// Zero if `earlier` is in fact later.
    fn sub(self, earlier: Instant) -> Duration {
        Duration(self.0.saturating_sub(earlier.0))
    }
}

/// How long a call may block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Deadline(pub(crate) u64);

impl Deadline {
    /// Do not wait at all.
    pub const NOW: Deadline = Deadline(0);
    /// Wait for as long as it takes.
    pub const NEVER: Deadline = Deadline(u64::MAX);

    pub const fn at(instant: Instant) -> Self {
        Self(instant.0)
    }

    pub(crate) fn passed(self) -> bool {
        self != Self::NEVER && (self == Self::NOW || self.0 <= crate::port::now())
    }
}

/// The deadline passed first. This is an ordinary result, not a fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedOut;
