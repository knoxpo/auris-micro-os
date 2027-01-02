//! Sleep: `[services.sleep]` in the settings, checked against the buttons and outputs of the board.

use auris_clock::{MOST_TIMES, TimeOfDay, Times};
use auris_sleep::unused::{LEAST_MS, MOST_MS, WrongSetting};

use crate::{
    Board, Clock, Device, Problem,
    drivers::{ACTIVE_LOW, IN_SLEEP, WAKE},
    target::Target,
    toml::{File, Section},
};

const MODE: &str = "mode";
const AFTER: &str = "after";
const WAKE_EVERY: &str = "wake_every";
const WAKE_AT: &str = "wake_at";
const OFF_AT: &str = "off_at";
const ON_AT: &str = "on_at";
const OFF_MODE: &str = "off_mode";
const TIMED_WAKE_IS_USE: &str = "timed_wake_is_use";
/// In seconds.
const UNITS: [(&str, u64); 4] = [("min", 60), ("s", 1), ("h", 3600), ("d", 86400)];
/// In seconds, and as text.
type Limits = (u64, u64, &'static str);
const EVERY_LIMITS: Limits = (1, 30 * 86400, "1s to 30d");
const AFTER_LIMITS: Limits = (LEAST_MS as u64 / 1000, MOST_MS as u64 / 1000, "10s to 24h");
/// The chip has two ways for low levels, with one pin each. Any number of pins with a high level takes one
/// of them.
const LOW_AT_MOST: usize = 2;

/// How the device sleeps, and what wakes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sleep {
    /// Light sleep in the idle time. Otherwise deep sleep, when the program asks for it.
    pub light: bool,
    /// How it sleeps between `off_at` and `on_at`.
    pub light_when_off: bool,
    /// Sleeps by itself after this time without use.
    pub after_seconds: Option<u32>,
    /// Whether a wake-up by time keeps it awake for that long too.
    pub timed_wake_is_use: bool,
    pub wake_every_seconds: Option<u32>,
    pub times: Times,
    /// Pins of buttons to 3.3 V that wake the device from deep sleep.
    pub high: Vec<u8>,
    /// Pins of buttons to ground that do.
    pub low: Vec<u8>,
    /// Pins of outputs that keep their level.
    pub keep: Vec<u8>,
    /// Pins of all buttons to 3.3 V, and of all to ground. They end a long light sleep.
    pub buttons: [Vec<u8>; 2],
}

impl Sleep {
    /// `clock` is `None` if there is no `[services.clock]`.
    pub fn read(section: &Section, clock: Option<&Clock>) -> Result<Self, Problem> {
        let refuse = |key, text| Err(section.problem(key, None, text));
        section.only(&[
            MODE,
            AFTER,
            WAKE_EVERY,
            WAKE_AT,
            OFF_AT,
            ON_AT,
            OFF_MODE,
            TIMED_WAKE_IS_USE,
        ])?;
        if !section.has(MODE) {
            let text = "[services.sleep] needs mode, which is \"light\" or \"deep\". After light sleep the program goes on, and after deep sleep it starts from its top";
            return refuse(MODE, text.into());
        }
        let light = is_light(section, MODE)?;
        let after_seconds = duration(section, AFTER, AFTER_LIMITS, "5min")?;
        let wake_every_seconds = duration(section, WAKE_EVERY, EVERY_LIMITS, "15min")?;
        for (key, other, why) in [
            (OFF_AT, ON_AT, "or the device never comes back by itself"),
            (ON_AT, OFF_AT, "or there is nothing to come back from"),
        ] {
            if section.has(key) && !section.has(other) {
                return refuse(key, format!("{key} needs {other}, {why}"));
            }
        }
        if section.has(OFF_MODE) && !section.has(OFF_AT) {
            let text = format!("{OFF_MODE} is only for the time between {OFF_AT} and {ON_AT}");
            return refuse(OFF_MODE, text);
        }
        if section.has(TIMED_WAKE_IS_USE) && after_seconds.is_none() {
            let text = format!(
                "{TIMED_WAKE_IS_USE} needs {AFTER}: it says whether a wake-up by time keeps the device awake for that long"
            );
            return refuse(TIMED_WAKE_IS_USE, text);
        }
        for key in [WAKE_EVERY, WAKE_AT] {
            if light && section.has(key) && after_seconds.is_none() {
                let text = format!(
                    "{key} needs {AFTER} in the mode light. Without it the device sleeps only while all threads wait, and a thread that waits wakes it itself"
                );
                return refuse(key, text);
            }
        }
        for key in [WAKE_AT, OFF_AT] {
            if section.has(key) && clock.is_none_or(|clock| clock.time_zone.is_none()) {
                let text = format!(
                    "{key} needs a time zone. Add time_zone to [services.clock], or \"UTC0\""
                );
                return refuse(key, text);
            }
        }
        Ok(Self {
            light,
            light_when_off: match section.has(OFF_MODE) {
                true => is_light(section, OFF_MODE)?,
                false => light,
            },
            after_seconds,
            timed_wake_is_use: match section.has(TIMED_WAKE_IS_USE) {
                true => section.flag(TIMED_WAKE_IS_USE)?,
                false => true,
            },
            wake_every_seconds,
            times: times(section)?,
            high: Vec::new(),
            low: Vec::new(),
            keep: Vec::new(),
            buttons: Default::default(),
        })
    }

    /// Whether it ever sleeps deep because of a setting.
    fn is_deep(&self) -> bool {
        !self.light || self.times.off_on.is_some() && !self.light_when_off
    }

    /// Whether it needs the code for light sleep.
    pub fn uses_light(&self) -> bool {
        self.light || self.times.off_on.is_some() && self.light_when_off
    }

    /// Whether it sleeps by itself, without a call of the program.
    pub fn is_by_itself(&self) -> bool {
        self.after_seconds.is_some() || self.times.off_on.is_some()
    }

    /// Adds the pins of the board, and refuses those that cannot do it. `file` is the board file.
    pub fn check(
        &mut self,
        section: &Section,
        file: &File,
        board_file: &str,
        board: &Board,
        target: &Target,
        warnings: &mut Vec<Problem>,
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
        let is_deep = self.is_deep();
        let mut wake = 0;
        for device in &board.devices {
            let Some(pin) = device.pin() else { continue };
            // In light sleep every pin can, and any number of them.
            if device.kind == "Button" {
                self.buttons[usize::from(is(device, ACTIVE_LOW))].push(pin);
            }
            if is(device, WAKE) && is_deep {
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
        let by_time = self.wake_every_seconds.is_some() || !self.times.is_empty();
        let text = match (self.light, by_time) {
            (false, false) if wake == 0 => format!(
                "nothing wakes this device: add {WAKE_EVERY}, or {WAKE} = true to a button in {board_file}"
            ),
            (true, false)
                if self.after_seconds.is_some() && self.buttons.iter().all(Vec::is_empty) =>
            {
                format!(
                    "nothing wakes this device {AFTER} that time: add {WAKE_EVERY}, or a button to {board_file}"
                )
            }
            _ => String::new(),
        };
        if !text.is_empty() {
            problems.push(section.problem("", None, text));
        }
        let mut warn = |key, text| warnings.push(section.problem(key, None, text));
        let buttons = self.buttons.iter().any(|pins| !pins.is_empty());
        let has_pin = if self.light { buttons } else { wake != 0 };
        let by_clock = [WAKE_AT, ON_AT].into_iter().find(|key| section.has(key));
        if let (Some(key), None) = (by_clock, self.wake_every_seconds) {
            // Without the time, `off_at` alone keeps it on by day and by night, with a button or without.
            if !has_pin {
                let text = format!(
                    "only a time of day wakes this device. So it stays awake until something has told it the time, also after an empty battery. {WAKE_EVERY} beside {key} works without the time"
                );
                warn(key, text);
            } else if key == WAKE_AT {
                let text = format!(
                    "until something has told this device the time, also after an empty battery, only a button wakes it. {WAKE_EVERY} beside {key} works without the time"
                );
                warn(key, text);
            }
        }
        if self.times.off_on.is_some() && !self.light_when_off && buttons && wake == 0 {
            let text = format!(
                "no button wakes this device between {OFF_AT} and {ON_AT}, because it sleeps deep then. Add {WAKE} = true to one in {board_file}, if one should"
            );
            warn(OFF_AT, text);
        }
        if let (Some(after), Some(every)) = (self.after_seconds, self.wake_every_seconds)
            && self.timed_wake_is_use
            && u64::from(after) * 2 > u64::from(every)
        {
            let text = format!(
                "this device is awake most of the time: after each step of {WAKE_EVERY}, it stays awake for the time in {AFTER}. Make {AFTER} much shorter, set {TIMED_WAKE_IS_USE} = false, or call sleep::now when the work is done"
            );
            warn(AFTER, text);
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

fn is_light(section: &Section, key: &str) -> Result<bool, Problem> {
    match section.text(key)? {
        "deep" => Ok(false),
        "light" => Ok(true),
        other => {
            let text = format!("there is no {key} {other}. Use light or deep");
            Err(section.problem(key, None, text))
        }
    }
}

/// In seconds. `None` if it is not there.
fn duration(
    section: &Section,
    key: &str,
    (least, most, limits): Limits,
    example: &str,
) -> Result<Option<u32>, Problem> {
    if !section.has(key) {
        return Ok(None);
    }
    let text = section.text(key)?;
    match seconds(text).filter(|seconds| (least..=most).contains(seconds)) {
        Some(seconds) => Ok(Some(seconds as u32)),
        None => {
            let text = format!(
                "{key} is {text}. Write a time from {limits}, as a whole number with s, min, h or d, such as {example}"
            );
            Err(section.problem(key, None, text))
        }
    }
}

/// Such as 15min.
fn seconds(text: &str) -> Option<u64> {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let unit = UNITS
        .iter()
        .find(|(unit, _)| *unit == &text[digits.len()..]);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()?.checked_mul(unit?.1)
}

fn times(section: &Section) -> Result<Times, Problem> {
    let time = |key: &str, text: &str| {
        TimeOfDay::parse(text).ok_or_else(|| {
            let text = format!("{key} has {text:?}. Write a time of day such as \"06:30\"");
            section.problem(key, None, text)
        })
    };
    let mut times = Times::NONE;
    if section.has(OFF_AT) {
        let [off, on] = [OFF_AT, ON_AT].map(|key| time(key, section.text(key)?));
        times = times.with_off_on(Some((off?, on?))).map_err(|_| {
            let text = format!("{ON_AT} is the same as {OFF_AT}");
            section.problem(ON_AT, None, text)
        })?;
    }
    if section.has(WAKE_AT) {
        let texts = section.texts(WAKE_AT)?;
        let wake = texts.into_iter().map(|text| time(WAKE_AT, text));
        let wake = wake.collect::<Result<Vec<_>, _>>()?;
        times = times.with_wake_at(&wake).map_err(|wrong| {
            let text = match wrong {
                WrongSetting::TooMany => format!("{WAKE_AT} has more than {MOST_TIMES} times"),
                WrongSetting::Twice => format!("{WAKE_AT} has the same time twice"),
                _ => format!(
                    "{WAKE_AT} has a time between {OFF_AT} and {ON_AT}, and then only {ON_AT} and a button wake the device"
                ),
            };
            section.problem(WAKE_AT, None, text)
        })?;
    }
    Ok(times)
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
