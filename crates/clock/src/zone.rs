//! Time zones in one line, as POSIX writes them, such as `CET-1CEST,M3.5.0,M10.5.0/3`.

use core::fmt;

use crate::utc::{DAY_S, Local, Utc, before_month, first_of, is_leap, weekday, year_of};

/// How far a place is from UTC, and when its summer time begins and ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    /// Seconds to add to UTC.
    normal: i32,
    summer: Option<Summer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Summer {
    offset: i32,
    begins: Rule,
    ends: Rule,
}

/// A day of each year, and the seconds from its start, on the clock that counts until then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rule {
    day: Day,
    time: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Day {
    /// Month, week from 1 to 5, where 5 is the last one, and weekday, where 0 is Sunday.
    OfMonth(u8, u8, u8),
    /// From 1 to 365. The 29 February never counts.
    WithoutLeap(u16),
    /// From 0 to 365.
    OfYear(u16),
}

/// Why this is no time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadZone(pub &'static str);

impl fmt::Display for BadZone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Zone {
    /// No time zone, and no summer time.
    pub const UTC: Self = Self {
        normal: 0,
        summer: None,
    };

    /// For a line that does not come from outside, best in a constant. Then a mistake in it does not compile.
    ///
    /// # Panics
    /// If [`parse`](Self::parse) fails.
    pub const fn new(line: &str) -> Self {
        match Self::parse(line) {
            Ok(zone) => zone,
            Err(_) => panic!("this is no time zone. `auris time zone` prints the right line"),
        }
    }

    /// Reads a line as POSIX has it: name and hours **behind** UTC. With summer time, then its name, and the
    /// days on which it begins and ends. So India, which is 5 hours and 30 minutes ahead, is `IST-5:30`.
    pub const fn parse(line: &str) -> Result<Self, BadZone> {
        let mut rest = Reader {
            line: line.as_bytes(),
            at: 0,
        };
        match rest.zone() {
            Ok(zone) if rest.at == rest.line.len() => Ok(zone),
            Ok(_) => Err(BadZone("there is something behind its end")),
            Err(problem) => Err(BadZone(problem)),
        }
    }

    /// The clock on the wall at this moment.
    pub fn local(&self, utc: Utc) -> Local {
        let utc = utc.seconds();
        Local::of(utc + i64::from(self.offset_at(utc)))
    }

    /// Seconds to add to UTC at this moment.
    pub fn offset(&self, utc: Utc) -> i32 {
        self.offset_at(utc.seconds())
    }

    fn offset_at(&self, utc: i64) -> i32 {
        let Some(summer) = &self.summer else {
            return self.normal;
        };
        let year = year_of((utc + i64::from(self.normal)).div_euclid(DAY_S) as i32);
        let [begins, ends] = self.changes(summer, year);
        // In the south, summer goes over the end of the year.
        let is_summer = match begins < ends {
            true => begins <= utc && utc < ends,
            false => !(ends <= utc && utc < begins),
        };
        if is_summer {
            summer.offset
        } else {
            self.normal
        }
    }

    /// When summer time begins and ends in this year, in UTC.
    fn changes(&self, summer: &Summer, year: i32) -> [i64; 2] {
        [
            summer.begins.in_year(year) - i64::from(self.normal),
            summer.ends.in_year(year) - i64::from(summer.offset),
        ]
    }

    /// The day on the wall, counted from the start of 1970.
    pub(crate) fn day(&self, utc: Utc) -> i32 {
        let utc = utc.seconds();
        (utc + i64::from(self.offset_at(utc))).div_euclid(DAY_S) as i32
    }

    /// When the clock on the wall shows this minute of this day. If it does so twice, that is the first time.
    /// If it never does, because summer time begins, it is the moment of that change.
    pub(crate) fn when(&self, day: i32, minute: u16) -> Utc {
        let wall = i64::from(day) * DAY_S + i64::from(minute) * 60;
        let other = self.summer.map_or(self.normal, |summer| summer.offset);
        let (most, least) = (self.normal.max(other), self.normal.min(other));
        let [early, late] = [most, least].map(|offset| wall - i64::from(offset));
        if self.offset_at(early) == most {
            return Utc::from_seconds(early);
        }
        if self.offset_at(late) == least {
            return Utc::from_seconds(late);
        }
        let changes = self.summer.map(|s| self.changes(&s, year_of(day)));
        let mut changes = changes.into_iter().flatten();
        let skipped = changes.find(|change| early < *change && *change <= late);
        Utc::from_seconds(skipped.unwrap_or(late))
    }
}

impl Rule {
    /// In seconds since 1970, on the clock of the wall.
    fn in_year(&self, year: i32) -> i64 {
        let leap = is_leap(year);
        let in_year = match self.day {
            Day::OfMonth(month, week, wanted) => {
                let (month, week) = (i32::from(month), i32::from(week));
                let first = first_of(year) + before_month(month, leap);
                let end = match month {
                    12 => first_of(year + 1),
                    _ => first_of(year) + before_month(month + 1, leap),
                };
                // Sunday is 6 there and 0 here.
                let wait = (i32::from(wanted) + 6 - weekday(first)).rem_euclid(7);
                let mut day = first + wait + 7 * (week - 1);
                if day >= end {
                    day -= 7;
                }
                day - first_of(year)
            }
            Day::WithoutLeap(day) => i32::from(day) - 1 + i32::from(leap && day > 59),
            Day::OfYear(day) => i32::from(day),
        };
        i64::from(first_of(year) + in_year) * DAY_S + i64::from(self.time)
    }
}

/// `?` does not work in constants yet.
macro_rules! get {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(problem) => return Err(problem),
        }
    };
}

type Part<T> = Result<T, &'static str>;

struct Reader<'a> {
    line: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    const fn next(&self) -> u8 {
        if self.at < self.line.len() {
            self.line[self.at]
        } else {
            0
        }
    }

    const fn takes(&mut self, byte: u8) -> bool {
        let is_there = self.next() == byte;
        if is_there {
            self.at += 1;
        }
        is_there
    }

    const fn zone(&mut self) -> Part<Zone> {
        get!(self.name());
        // The line counts to the west.
        let normal = -get!(self.time(24));
        if self.at == self.line.len() {
            return Ok(Zone {
                normal,
                summer: None,
            });
        }
        get!(self.name());
        let offset = match self.next() {
            b',' | 0 => normal + 3600,
            _ => -get!(self.time(24)),
        };
        if self.at == self.line.len() {
            return Err("it has summer time, but not when that begins and ends");
        }
        let begins = get!(self.rule());
        let ends = get!(self.rule());
        Ok(Zone {
            normal,
            summer: Some(Summer {
                offset,
                begins,
                ends,
            }),
        })
    }

    const fn name(&mut self) -> Part<()> {
        let quoted = self.takes(b'<');
        let start = self.at;
        loop {
            let good = match self.next() {
                b'0'..=b'9' | b'+' | b'-' => quoted,
                byte => byte.is_ascii_alphabetic(),
            };
            if !good {
                break;
            }
            self.at += 1;
        }
        let long_enough = self.at - start >= 3;
        if !long_enough || quoted && !self.takes(b'>') {
            return Err("a name in it needs 3 letters or more, or < and > around it");
        }
        Ok(())
    }

    const fn number(&mut self, most: i32) -> Part<i32> {
        let start = self.at;
        let mut number = 0;
        while self.next().is_ascii_digit() && self.at - start < 3 {
            number = number * 10 + (self.next() - b'0') as i32;
            self.at += 1;
        }
        if self.at == start || number > most {
            return Err("a number in it is missing or too large");
        }
        Ok(number)
    }

    /// Hours, and minutes and seconds if there are any, in seconds.
    const fn time(&mut self, hours: i32) -> Part<i32> {
        let sign = if self.takes(b'-') {
            -1
        } else {
            self.takes(b'+');
            1
        };
        let mut time = get!(self.number(hours)) * 3600;
        if self.takes(b':') {
            time += get!(self.number(59)) * 60;
            if self.takes(b':') {
                time += get!(self.number(59));
            }
        }
        Ok(sign * time)
    }

    const fn rule(&mut self) -> Part<Rule> {
        if !self.takes(b',') {
            return Err("it needs a comma and a day for the begin and for the end of summer time");
        }
        let day = if self.takes(b'M') {
            let month = get!(self.number(12));
            let dot = self.takes(b'.');
            let week = get!(self.number(5));
            let dots = self.takes(b'.') && dot;
            let weekday = get!(self.number(6));
            if !dots || month == 0 || week == 0 {
                return Err("a day in it is not as in M3.5.0");
            }
            Day::OfMonth(month as u8, week as u8, weekday as u8)
        } else if self.takes(b'J') {
            match get!(self.number(365)) {
                0 => return Err("a day in it is J0, and they begin with J1"),
                day => Day::WithoutLeap(day as u16),
            }
        } else {
            Day::OfYear(get!(self.number(365)) as u16)
        };
        // Newer lines use up to a week, also backwards.
        let time = if self.takes(b'/') {
            get!(self.time(167))
        } else {
            2 * 3600
        };
        Ok(Rule { day, time })
    }
}
