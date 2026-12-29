//! Times of day that come back each day. The schedules of sleep are made of them. What happens if the time
//! jumps is decided here, so that nothing runs twice and nothing is left out in silence. Only if the time goes
//! back by more than a day, days come again, and what is due on them as well.

use crate::{Utc, Zone};

/// Something that is due at one minute of each day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Daily {
    /// From 0 to 1439, on the clock of the wall.
    minute: u16,
    /// The last day that counts as done, from 1970.
    done: i32,
}

impl Daily {
    /// Only what lies ahead counts, so nothing is caught up. For the first time that is known.
    pub fn new(minute: u16, now: Utc, zone: &Zone) -> Self {
        Self {
            minute,
            done: Self::latest(minute, now, zone),
        }
    }

    pub(crate) fn minute(&self) -> u16 {
        self.minute
    }

    /// Minute and day, to keep them.
    pub(crate) fn parts(self) -> (u16, i32) {
        (self.minute, self.done)
    }

    pub(crate) fn from_parts(minute: u16, done: i32) -> Self {
        Self { minute, done }
    }

    /// The last day on which this minute has passed.
    fn latest(minute: u16, now: Utc, zone: &Zone) -> i32 {
        let today = zone.day(now);
        today - i32::from(zone.when(today, minute) > now)
    }

    /// How many days are due. If it is more than one, it runs once, and the others are missed. After this,
    /// they count as done.
    pub fn due(&mut self, now: Utc, zone: &Zone) -> u32 {
        let latest = Self::latest(self.minute, now, zone);
        let due = (latest - self.done).max(0);
        // A time that was years ahead has jumped back. Without the limit, nothing would run for years.
        self.done = self.done.clamp(latest, latest + 1);
        due as u32
    }

    /// When it is due next.
    pub fn next(&self, now: Utc, zone: &Zone) -> Utc {
        let done = self.done.min(Self::latest(self.minute, now, zone) + 1);
        zone.when(done + 1, self.minute)
    }
}

/// The time from one minute of the day to another, in which a device is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Night {
    pub begins: u16,
    pub ends: u16,
}

impl Night {
    pub fn holds(&self, now: Utc, zone: &Zone) -> bool {
        let last = |minute| zone.when(Daily::latest(minute, now, zone), minute);
        last(self.begins) > last(self.ends)
    }

    /// The first time after this moment at which the night begins, whether it is night now or not.
    pub(crate) fn next_begin(&self, now: Utc, zone: &Zone) -> Utc {
        Self::after(self.begins, now, zone)
    }

    /// The first end after this moment.
    pub(crate) fn next_end(&self, now: Utc, zone: &Zone) -> Utc {
        Self::after(self.ends, now, zone)
    }

    fn after(minute: u16, now: Utc, zone: &Zone) -> Utc {
        zone.when(Daily::latest(minute, now, zone) + 1, minute)
    }
}
