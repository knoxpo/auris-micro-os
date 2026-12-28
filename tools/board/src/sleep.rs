//! Sleep: `[services.sleep]` in the settings, checked against the buttons and outputs of the board.

use crate::{
    Board, Device, Problem,
    drivers::{ACTIVE_LOW, IN_SLEEP, WAKE},
    target::Target,
    toml::{File, Section},
};

const MODE: &str = "mode";
const WAKE_EVERY: &str = "wake_every";
/// Agreed, but not built yet.
const PLANNED: [&str; 5] = ["after", "wake_at", "off_at", "on_at", "off_mode"];
/// In seconds.
const UNITS: [(&str, u64); 4] = [("min", 60), ("s", 1), ("h", 3600), ("d", 86400)];
const SHORTEST: u64 = 1;
const LONGEST: u64 = 30 * 86400;
/// The chip has two ways for low levels, with one pin each. Any number of pins with a high level takes one
/// of them.
const LOW_AT_MOST: usize = 2;

/// How the device sleeps, and what wakes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sleep {
    /// Light sleep in the idle time. Otherwise deep sleep, when the program asks for it.
    pub light: bool,
    pub wake_every_seconds: Option<u32>,
    /// Pins of buttons to 3.3 V that wake the device.
    pub high: Vec<u8>,
    /// Pins of buttons to ground that do.
    pub low: Vec<u8>,
    /// Pins of outputs that keep their level.
    pub keep: Vec<u8>,
}

impl Sleep {
    pub fn read(section: &Section) -> Result<Self, Problem> {
        let refuse = |key, text| Err(section.problem(key, None, text));
        if let Some(key) = section.keys().find(|key| PLANNED.contains(key)) {
            let text = format!("{key} is planned and does not work yet. Remove it");
            return refuse(key, text);
        }
        section.only(&[MODE, WAKE_EVERY])?;
        if !section.has(MODE) {
            let text = "[services.sleep] needs mode, which is \"light\" or \"deep\". After light sleep the program goes on, and after deep sleep it starts from its top";
            return refuse(MODE, text.into());
        }
        let light = match section.text(MODE)? {
            "deep" => false,
            "light" => true,
            other => return refuse(MODE, format!("there is no mode {other}. Use light or deep")),
        };
        let mut wake_every_seconds = None;
        if section.has(WAKE_EVERY) {
            if light {
                let text = format!(
                    "{WAKE_EVERY} is only for the mode deep. In light sleep, a thread that waits wakes the device itself. Remove it"
                );
                return refuse(WAKE_EVERY, text);
            }
            let text = section.text(WAKE_EVERY)?;
            wake_every_seconds = seconds(text);
            if wake_every_seconds.is_none() {
                let text = format!(
                    "{WAKE_EVERY} is {text}. Write a time from 1s to 30d, as a whole number with s, min, h or d, such as 15min"
                );
                return refuse(WAKE_EVERY, text);
            }
        }
        Ok(Self {
            light,
            wake_every_seconds,
            ..Self::default()
        })
    }

    /// Adds the pins of the board, and refuses those that cannot do it. `file` is the board file.
    pub fn check(
        &mut self,
        section: &Section,
        file: &File,
        board_file: &str,
        board: &Board,
        target: &Target,
    ) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut refuse = |device: &Device, key, text| {
            let all = file.root().table("devices");
            let section = all.and_then(|all| all.table(&device.name));
            problems.extend(section.map(|section| section.problem(key, None, text)));
        };
        let is = |device: &Device, key| {
            let mut fields = device.fields.iter();
            fields.any(|(name, value)| *name == key && value == "true")
        };
        let at_start = |pin: u8| match target.pins.strapping.iter().any(|(p, _)| *p == pin) {
            true => {
                ". The chip also reads this pin when it starts, and what it does after deep sleep is not tested yet"
            }
            false => "",
        };
        let mut wake = 0;
        for device in &board.devices {
            let Some(pin) = device.pin() else { continue };
            // In light sleep every pin can, and any number of them.
            if is(device, WAKE) && !self.light {
                wake += 1;
                if !target.pins.deep_sleep_wake.contains(&pin) {
                    let text = format!(
                        "{} cannot wake the chip from deep sleep on pin {pin}{}. Use one of {}",
                        device.name,
                        at_start(pin),
                        list(&target.pins.deep_sleep_wake)
                    );
                    refuse(device, WAKE, text);
                } else if !is(device, ACTIVE_LOW) {
                    self.high.push(pin);
                } else if self.low.len() + usize::from(!self.high.is_empty()) < LOW_AT_MOST {
                    self.low.push(pin);
                } else {
                    refuse(device, WAKE, too_many(&device.name, self.low.len()));
                }
            }
            if device.keeps_in_sleep {
                if target.pins.deep_sleep_hold.contains(&pin) {
                    self.keep.push(pin);
                } else {
                    let text = format!(
                        "{} cannot keep its level in deep sleep on pin {pin}{}. Use one of {}, or {IN_SLEEP} = \"off\"",
                        device.name,
                        at_start(pin),
                        list(&target.pins.deep_sleep_hold)
                    );
                    refuse(device, IN_SLEEP, text);
                }
            }
        }
        // A button to 3.3 V after two to ground.
        if !self.high.is_empty() && self.low.len() == LOW_AT_MOST {
            let last = self.low[LOW_AT_MOST - 1];
            let mut devices = board.devices.iter();
            if let Some(device) = devices.find(|d| d.pin() == Some(last)) {
                refuse(device, WAKE, too_many(&device.name, 1));
            }
        }
        if !self.light && wake == 0 && self.wake_every_seconds.is_none() {
            let text = format!(
                "nothing wakes this device: add {WAKE_EVERY}, or {WAKE} = true to a button in {board_file}"
            );
            problems.push(section.problem("", None, text));
        }
        problems
    }

    /// One bit for each pin.
    pub fn bits(pins: &[u8]) -> u64 {
        pins.iter().fold(0, |bits, pin| bits | 1 << pin)
    }
}

fn too_many(name: &str, before: usize) -> String {
    let limit = match before {
        LOW_AT_MOST => "two buttons to ground",
        _ => "one button to ground beside those to 3.3 V",
    };
    format!(
        "{name} is one too many: only {limit} can wake the chip from deep sleep. Wire it to 3.3 V, with {ACTIVE_LOW} = false. There is no limit for those"
    )
}

/// Such as 15min.
fn seconds(text: &str) -> Option<u32> {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let unit = UNITS
        .iter()
        .find(|(unit, _)| *unit == &text[digits.len()..]);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds = digits.parse::<u64>().ok()?.checked_mul(unit?.1)?;
    let fits = (SHORTEST..=LONGEST).contains(&seconds);
    fits.then(|| u32::try_from(seconds).ok())?
}

/// Such as 4, 13, 14, 25 to 27 or 39.
fn list(pins: &[u8]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for run in pins.chunk_by(|a, b| a + 1 == *b) {
        match run {
            [first, _, .., last] => parts.push(format!("{first} to {last}")),
            _ => parts.extend(run.iter().map(u8::to_string)),
        }
    }
    match parts.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} or {last}", before.join(", ")),
        _ => parts.concat(),
    }
}
