//! Moments, and what a calendar calls them.

use core::fmt;

pub(crate) const DAY_S: i64 = 86_400;

/// A moment, in milliseconds since the start of 1970, without a time zone. Leap seconds do not count.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Utc(u64);

impl Utc {
    /// From milliseconds since 1970, without leap seconds, as computers and phones count.
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    /// Milliseconds since 1970.
    pub const fn as_millis(self) -> u64 {
        self.0
    }

    pub(crate) const fn seconds(self) -> i64 {
        (self.0 / 1000) as i64
    }

    pub(crate) const fn from_seconds(seconds: i64) -> Self {
        Self(if seconds < 0 {
            0
        } else {
            seconds as u64 * 1000
        })
    }
}

/// Such as `2026-12-29 14:02:11 UTC`.
impl fmt::Display for Utc {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} UTC", Local::of(self.seconds()))
    }
}

impl fmt::Debug for Utc {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];
}

/// What a clock and a calendar on the wall show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    /// Such as 2026.
    pub year: u16,
    /// From 1.
    pub month: u8,
    /// From 1.
    pub day: u8,
    /// The day of the week.
    pub weekday: Weekday,
    /// From 0 to 23.
    pub hour: u8,
    /// From 0 to 59.
    pub minute: u8,
    /// From 0 to 59.
    pub second: u8,
}

impl Local {
    /// From seconds since 1970, with the time zone already added.
    pub(crate) fn of(seconds: i64) -> Self {
        let day = seconds.div_euclid(DAY_S) as i32;
        let second = seconds.rem_euclid(DAY_S) as u32;
        let (year, month, of_month) = date(day);
        Self {
            year: year as u16,
            month: month as u8,
            day: of_month as u8,
            weekday: Weekday::ALL[weekday(day) as usize],
            hour: (second / 3600) as u8,
            minute: (second / 60 % 60) as u8,
            second: (second % 60) as u8,
        }
    }
}

/// Such as `2026-12-29 15:02:11`.
impl fmt::Display for Local {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// 0 is Monday. The first day of 1970 was a Thursday.
pub(crate) const fn weekday(day: i32) -> i32 {
    (day + 3).rem_euclid(7)
}

pub(crate) const fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// The first day of this year, counted from the start of 1970. For the years from 1 on.
pub(crate) const fn first_of(year: i32) -> i32 {
    let before = year - 1;
    before * 365 + before / 4 - before / 100 + before / 400 - 719_162
}

/// How many days of the year have passed when this month begins. 1 is January.
pub(crate) const fn before_month(month: i32, leap: bool) -> i32 {
    const DAYS: [i16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    DAYS[month as usize - 1] as i32 + (leap && month > 2) as i32
}

pub(crate) const fn year_of(day: i32) -> i32 {
    // Never too early. Each four years, it is one more day too late.
    let mut year = 1970 + day.div_euclid(365);
    while first_of(year) > day {
        year -= 1;
    }
    year
}

/// Year, month and day of the month.
fn date(day: i32) -> (i32, i32, i32) {
    let year = year_of(day);
    let leap = is_leap(year);
    let in_year = day - first_of(year);
    let mut month = 12;
    while before_month(month, leap) > in_year {
        month -= 1;
    }
    (year, month, in_year - before_month(month, leap) + 1)
}
