//! The time of day: `[services.clock]` in the settings.

use auris_clock::Zone;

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
}
