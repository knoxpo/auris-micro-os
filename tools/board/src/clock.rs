//! The time of day: `[services.clock]` in the settings.

use auris_clock::{Utc, Zone};

use crate::{Problem, toml::Section};

const TIME_ZONE: &str = "time_zone";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    /// In the POSIX form, and checked with the code that the device uses.
    pub time_zone: Option<String>,
}

impl Clock {
    pub fn read(section: &Section) -> Result<Self, Problem> {
        section.only(&[TIME_ZONE])?;
        if !section.has(TIME_ZONE) {
            return Ok(Self::default());
        }
        let line = section.text(TIME_ZONE)?;
        if let Err(why) = Zone::parse(line) {
            // Such as Europe/Berlin, which everybody tries first.
            let place = match line.contains('/') && !line.contains(',') {
                true => line,
                false => "Europe/Berlin",
            };
            let text = format!(
                "{TIME_ZONE} is {line:?}, and that is no time zone: {why}. It is a line such as \"CET-1CEST,M3.5.0,M10.5.0/3\". `auris time zone {place}` prints the one for a place"
            );
            return Err(section.problem(TIME_ZONE, None, text));
        }
        Ok(Self {
            time_zone: Some(line.to_owned()),
        })
    }

    /// Seconds to add to UTC, without and with summer time.
    fn offsets(&self) -> Option<(i32, i32)> {
        let zone = Zone::parse(self.time_zone.as_ref()?).ok()?;
        // The 1st of January and the 1st of July of 2027. It is summer in one of them, if ever.
        let [january, july] =
            [1_798_761_600_000, 1_814_400_000_000].map(|ms| zone.offset(Utc::from_millis(ms)));
        Some((january.min(july), january.max(july)))
    }

    /// The time zone in words, such as "1 hour ahead of UTC, and 2 hours in summer".
    pub fn zone_in_words(&self) -> Option<String> {
        let (normal, summer) = self.offsets()?;
        Some(match summer == normal {
            true => distance(normal),
            false if normal < 0 && summer <= 0 => format!(
                "{}, and {} in summer",
                distance(normal),
                match summer {
                    0 => "the same".to_owned(),
                    _ => hours(summer),
                }
            ),
            false if normal > 0 => {
                format!("{}, and {} in summer", distance(normal), hours(summer))
            }
            false => format!("{}, and {} in summer", distance(normal), distance(summer)),
        })
    }

    /// A line such as UTC+2 is right, but means the opposite of what most people read.
    pub fn check(&self, section: &Section, warnings: &mut Vec<Problem>) {
        let (Some(line), Some((offset, _))) = (&self.time_zone, self.offsets()) else {
            return;
        };
        let name = line.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
        if offset == 0 || !["UTC", "GMT"].contains(&name) {
            return;
        }
        let text = format!(
            "{TIME_ZONE} is {line:?}, and that is {}, because the number in it counts to the west. Write \"{}\" for a place that is {}, or \"{}\" for one that is {}",
            distance(offset),
            without_doubt(offset),
            distance(offset),
            without_doubt(-offset),
            distance(-offset),
        );
        warnings.push(section.problem(TIME_ZONE, None, text));
    }
}

fn split(offset: i32) -> (u32, u32) {
    let minutes = offset.unsigned_abs() / 60;
    (minutes / 60, minutes % 60)
}

fn hours(offset: i32) -> String {
    let many = |n: u32, word| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    match split(offset) {
        (0, minutes) => many(minutes, "minute"),
        (whole, 0) => many(whole, "hour"),
        (whole, minutes) => {
            format!("{} and {}", many(whole, "hour"), many(minutes, "minute"))
        }
    }
}

fn distance(offset: i32) -> String {
    match offset {
        0 => "the same as UTC".to_owned(),
        1.. => format!("{} ahead of UTC", hours(offset)),
        _ => format!("{} behind UTC", hours(offset)),
    }
}

/// The line that the database of time zones has for such a place. Its name has the sign that people expect.
fn without_doubt(offset: i32) -> String {
    let (hours, minutes) = split(offset);
    let (name, line) = if offset < 0 { ('-', "") } else { ('+', "-") };
    match minutes {
        0 => format!("<{name}{hours:02}>{line}{hours}"),
        _ => format!("<{name}{hours:02}{minutes:02}>{line}{hours}:{minutes:02}"),
    }
}
