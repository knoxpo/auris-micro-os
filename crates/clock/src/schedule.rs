//! When a device wakes, goes off and comes on, by the time of day.
//!
//! [`Times`] is what is set, and [`Schedule`] what the device has to remember with it. Both are plain values: the
//! caller brings the time, and memory that survives sleep.

use core::fmt;

use auris_sleep::unused::WrongSetting;

use crate::{Daily, Night, Utc, Zone, utc::DAY_S};

/// There can be this many times to wake.
pub const MOST_TIMES: usize = 8;

/// A time on the clock of the wall, such as 22:00.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    /// # Panics
    /// If the hour is above 23, or the minute above 59. In a constant, that is an error of the compiler.
    pub const fn new(hour: u8, minute: u8) -> Self {
        assert!(hour < 24 && minute < 60, "a time of day is 00:00 to 23:59");
        Self(hour as u16 * 60 + minute as u16)
    }

    /// Reads a time such as `06:30`, with two digits each.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = |text: &str| match text.as_bytes() {
            [a @ b'0'..=b'9', b @ b'0'..=b'9'] => Some((a - b'0') * 10 + b - b'0'),
            _ => None,
        };
        let (hour, minute) = text.split_once(':')?;
        let (hour, minute) = (digits(hour)?, digits(minute)?);
        (hour < 24 && minute < 60).then(|| Self::new(hour, minute))
    }

    /// From 0 to 23.
    pub const fn hour(self) -> u8 {
        (self.0 / 60) as u8
    }

    /// From 0 to 59.
    pub const fn minute(self) -> u8 {
        (self.0 % 60) as u8
    }

    /// Of the day, from 0 to 1439.
    pub(crate) const fn of_day(self) -> u16 {
        self.0
    }
}

/// Such as `06:30`.
impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour(), self.minute())
    }
}

/// What is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// The times to wake at, in any order.
    pub wake_at: [Option<TimeOfDay>; MOST_TIMES],
    /// When the device goes off, and when it comes on again.
    pub off_on: Option<(TimeOfDay, TimeOfDay)>,
}

impl Times {
    pub const NONE: Self = Self {
        wake_at: [None; MOST_TIMES],
        off_on: None,
    };

    /// The same with these times to wake.
    pub fn with_wake_at(mut self, times: &[TimeOfDay]) -> Result<Self, WrongSetting> {
        if times.len() > MOST_TIMES {
            return Err(WrongSetting::TooMany);
        }
        self.wake_at = [None; MOST_TIMES];
        for (place, time) in self.wake_at.iter_mut().zip(times) {
            *place = Some(*time);
        }
        self.checked()
    }

    /// The same with these times for off and on.
    pub fn with_off_on(
        mut self,
        off_on: Option<(TimeOfDay, TimeOfDay)>,
    ) -> Result<Self, WrongSetting> {
        self.off_on = off_on;
        self.checked()
    }

    fn checked(self) -> Result<Self, WrongSetting> {
        let mut times = self.wake_at.iter().flatten().enumerate();
        if times.any(|(i, time)| self.wake_at[..i].contains(&Some(*time))) {
            return Err(WrongSetting::Twice);
        }
        if let Some((off, on)) = self.off_on {
            if off == on {
                return Err(WrongSetting::Twice);
            }
            // Both ends count. At `on` it comes on anyway.
            let is_off = |time: &TimeOfDay| match off < on {
                true => off <= *time && *time <= on,
                false => off <= *time || *time <= on,
            };
            if self.wake_at.iter().flatten().any(is_off) {
                return Err(WrongSetting::WhileOff);
            }
        }
        Ok(self)
    }

    /// Whether anything is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::NONE
    }

    fn night(&self) -> Option<Night> {
        self.off_on.map(|(off, on)| Night {
            begins: off.of_day(),
            ends: on.of_day(),
        })
    }
}

/// What an alarm is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// A step of `wake_every`, or a time that the program set.
    Other = 0,
    WakeAt = 1,
    OnAt = 2,
    /// It sleeps light, and has to go off now.
    OffAt = 3,
}

/// Which of the times have come. Belongs into memory that survives sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// In the order of the settings. A place counts only if its minute is the one that is set there.
    entries: [Option<Daily>; MOST_TIMES],
    /// The day on which the device came on last, from 1970.
    came_on: i32,
    /// What the device sleeps for, and until when.
    alarm: Option<(Utc, Due)>,
    /// How many times to wake were passed, and ran together with another one.
    pub missed: u32,
}

impl Default for Schedule {
    fn default() -> Self {
        Self::NEW
    }
}

/// The length of a kept [`Schedule`].
pub const SCHEDULE_LEN: usize = MOST_TIMES * 6 + 4 + 9 + 4;
/// The minute of a place without an entry.
const NO_MINUTE: u16 = u16::MAX;

impl Schedule {
    /// Nothing has come yet.
    pub const NEW: Self = Self {
        entries: [None; MOST_TIMES],
        came_on: i32::MIN,
        alarm: None,
        missed: 0,
    };

    /// After a correction of the clock, `on_at` can lie a little ahead again. If the device came on for it already,
    /// it does not go off for this short time.
    const JUST_CAME_ON_MS: u64 = 3_600_000;

    /// Takes over what is set now. For a time that is new, only what lies ahead counts. Returns whether anything
    /// has changed.
    pub fn follow(&mut self, times: &Times, now: Utc, zone: &Zone) -> bool {
        let old = self.entries;
        self.entries = times.wake_at.map(|time| {
            let minute = time?.of_day();
            let known = old.iter().flatten().find(|entry| entry.minute() == minute);
            Some(known.copied().unwrap_or(Daily::new(minute, now, zone)))
        });
        self.entries != old
    }

    /// Whether the device should be off at this moment.
    pub fn is_off(&self, times: &Times, at: Utc, zone: &Zone) -> bool {
        times.night().is_some_and(|night| {
            night.holds(at, zone) && {
                let on = night.next_end(at, zone);
                !(self.came_on_at(on, zone)
                    && on.as_millis() - at.as_millis() <= Self::JUST_CAME_ON_MS)
            }
        })
    }

    fn came_on_at(&self, on: Utc, zone: &Zone) -> bool {
        zone.day(on) == self.came_on
    }

    /// When the device comes on next.
    fn next_on(&self, night: Night, at: Utc, zone: &Zone) -> Utc {
        let on = night.next_end(at, zone);
        if self.came_on_at(on, zone) && on.as_millis() - at.as_millis() <= Self::JUST_CAME_ON_MS {
            return night.next_end(on, zone);
        }
        on
    }

    /// The next time to go off.
    pub fn next_off(times: &Times, now: Utc, zone: &Zone) -> Option<Utc> {
        Some(times.night()?.next_begin(now, zone))
    }

    /// Finds out for how long the device sleeps, in microseconds, and remembers what for. `other` is how long it
    /// would sleep without the time of day. `goes_off` says that it has to wake at `off_at`, to sleep in another way
    /// from then on.
    pub fn plan(
        &mut self,
        times: &Times,
        now: Utc,
        zone: &Zone,
        other: Option<u64>,
        goes_off: bool,
    ) -> Option<u64> {
        self.follow(times, now, zone);
        self.missed = 0;
        let later = |us: u64| Utc::from_millis(now.as_millis().saturating_add(us.div_ceil(1000)));
        let entries = self.entries.iter().flatten().map(|entry| {
            // One that has passed while the device was awake runs now.
            let is_due = entry.clone().due(now, zone) > 0;
            (
                if is_due { now } else { entry.next(now, zone) },
                Due::WakeAt,
            )
        });
        let others = other.map(|us| (later(us), Due::Other));
        let mut first = entries.chain(others).min_by_key(|(at, _)| *at);
        if let Some(night) = times.night() {
            let on = |at| (self.next_on(night, at, zone), Due::OnAt);
            if self.is_off(times, now, zone) {
                // Only this and a button wake it.
                first = Some(on(now));
            } else {
                // While it should be off, nothing else wakes it.
                first = first.map(|first| match self.is_off(times, first.0, zone) {
                    true => on(first.0),
                    false => first,
                });
                let off = goes_off.then(|| (night.next_begin(now, zone), Due::OffAt));
                let night = [on(now)].into_iter().chain(off);
                first = night.chain(first).min_by_key(|(at, _)| *at);
            }
        }
        self.alarm = first;
        let (at, due) = first?;
        match (due, other) {
            // To the microsecond.
            (Due::Other, Some(other)) => Some(other),
            _ => Some((at.as_millis() - now.as_millis()) * 1000),
        }
    }

    /// The alarm came, and the device is awake because of it. All that was due counts as done, so it does not run
    /// again, also if the clock is a little behind now. Without an alarm, nothing happens.
    pub fn woke(&mut self, now: Utc, zone: &Zone) -> Option<Due> {
        let (at, due) = self.alarm.take()?;
        let now = now.max(at);
        if due == Due::OnAt {
            self.came_on = zone.day(at);
        }
        if matches!(due, Due::WakeAt | Due::OnAt) {
            let entries = self.entries.iter_mut().flatten();
            let passed: u32 = entries.map(|entry| entry.due(now, zone)).sum();
            self.missed = passed.saturating_sub(u32::from(due == Due::WakeAt));
        }
        Some(due)
    }

    /// Something else woke the device, so the alarm does not count any more.
    pub fn forget_alarm(&mut self) {
        self.alarm = None;
    }

    /// What the device sleeps for, and until when.
    pub fn alarm(&self) -> Option<(Utc, Due)> {
        self.alarm
    }

    /// What `auris inspect power` says about it. `now` is `None` if the time or the zone is not known. `light` says
    /// how the device sleeps while it is off, and `goes_off` is as for [`plan`](Self::plan).
    pub fn show(
        &self,
        out: &mut dyn fmt::Write,
        times: &Times,
        now: Option<(Utc, Zone)>,
        light: bool,
        goes_off: bool,
    ) -> fmt::Result {
        if let Some((off, on)) = times.off_on {
            let how = if light { "light" } else { "deep" };
            writeln!(out, "off        from {off} to {on}, and sleeps {how} then")?;
        }
        if times.wake_at.iter().any(Option::is_some) {
            out.write_str("wakes at  ")?;
            for time in times.wake_at.iter().flatten() {
                write!(out, " {time}")?;
            }
            out.write_str("\n")?;
        }
        if times.is_empty() {
            return Ok(());
        }
        let Some((now, zone)) = now else {
            return out.write_str("next       unknown, as the time is\n");
        };
        let mut after = *self;
        after.plan(times, now, &zone, None, goes_off);
        match after.alarm {
            Some((at, due)) => {
                let to = match due {
                    Due::OnAt => "to come on",
                    Due::OffAt => "to go off",
                    _ => "to wake",
                };
                writeln!(out, "next       {}, {to}", zone.local(at))
            }
            None => Ok(()),
        }
    }

    pub fn to_bytes(&self) -> [u8; SCHEDULE_LEN] {
        let mut bytes = [0; SCHEDULE_LEN];
        let (entries, rest) = bytes.split_at_mut(MOST_TIMES * 6);
        for (to, entry) in entries.as_chunks_mut::<6>().0.iter_mut().zip(self.entries) {
            let (minute, done) = entry.map_or((NO_MINUTE, 0), Daily::parts);
            to[..2].copy_from_slice(&minute.to_le_bytes());
            to[2..].copy_from_slice(&done.to_le_bytes());
        }
        rest[..4].copy_from_slice(&self.came_on.to_le_bytes());
        // 0 is an alarm that nobody has set.
        let (at, due) = self
            .alarm
            .map_or((0, 0), |(at, due)| (at.as_millis(), due as u8 + 1));
        rest[4..12].copy_from_slice(&at.to_le_bytes());
        rest[12] = due;
        rest[13..].copy_from_slice(&self.missed.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8; SCHEDULE_LEN]) -> Self {
        fn four(bytes: &[u8]) -> [u8; 4] {
            core::array::from_fn(|i| bytes[i])
        }
        let (entries, rest) = bytes.split_at(MOST_TIMES * 6);
        let due = match rest[12] {
            1 => Some(Due::Other),
            2 => Some(Due::WakeAt),
            3 => Some(Due::OnAt),
            4 => Some(Due::OffAt),
            _ => None,
        };
        let at = u64::from_le_bytes(core::array::from_fn(|i| rest[4 + i]));
        Self {
            entries: core::array::from_fn(|i| {
                let entry = &entries[6 * i..];
                let minute = u16::from_le_bytes([entry[0], entry[1]]);
                let done = i32::from_le_bytes(four(&entry[2..]));
                (i64::from(minute) * 60 < DAY_S).then(|| Daily::from_parts(minute, done))
            }),
            came_on: i32::from_le_bytes(four(rest)),
            alarm: due.map(|due| (Utc::from_millis(at), due)),
            missed: u32::from_le_bytes(four(&rest[13..])),
        }
    }
}
