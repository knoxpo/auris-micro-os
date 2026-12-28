//! The power service: `[services.power]` in the settings, checked against the board.

use crate::{
    Board, Problem,
    drivers::{CALIBRATION, LOWER, UPPER},
    toml::Section,
};

/// Its field in the board module.
pub const FIELD: &str = "power";
const LOW: &str = "low_mv";
const ENOUGH: &str = "enough_mv";
const MONITOR: &str = "monitor";
/// Known words for sources that do not work yet.
const PLANNED: [&str; 4] = ["usb", "poe", "harvested", "hybrid"];
/// In millivolts, what the ADC can tell on the pin itself. `auris::wiring` says the same.
const ON_THE_PIN: [u64; 2] = [150, 2200];

/// Where the power comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Power {
    Mains,
    Battery {
        /// The device that measures the voltage. The service takes it over.
        monitor: String,
        low_mv: u32,
        enough_mv: u32,
    },
}

impl Power {
    pub fn read(section: &Section) -> Result<Self, Problem> {
        let refuse = |key, text| Err(section.problem(key, None, text));
        match section.text("source")? {
            "mains" => {
                section.only(&["source"])?;
                Ok(Self::Mains)
            }
            "battery" => {
                section.only(&["source", MONITOR, LOW, ENOUGH])?;
                let monitor = section.text(MONITOR)?.to_owned();
                let low_mv = section.number(LOW, 1..=1_000_000)?;
                let enough_mv = section.number(ENOUGH, 1..=1_000_000)?;
                if low_mv >= enough_mv {
                    let text = format!(
                        "{ENOUGH} has to be above {LOW}, which is {low_mv}. In between, the answer stays as it was, so that it does not change all the time"
                    );
                    return refuse(ENOUGH, text);
                }
                Ok(Self::Battery {
                    monitor,
                    low_mv,
                    enough_mv,
                })
            }
            "none" => refuse(
                "source",
                "a device without the power service has no [services.power]. Remove the table"
                    .into(),
            ),
            planned if PLANNED.contains(&planned) => refuse(
                "source",
                format!(
                    "the source {planned} is planned and does not work yet. Use battery or mains"
                ),
            ),
            other => refuse(
                "source",
                format!("there is no source {other}. Use battery or mains"),
            ),
        }
    }

    /// Whether the board has what the service needs.
    pub fn check(
        &self,
        section: &Section,
        board: &Board,
        warnings: &mut Vec<Problem>,
    ) -> Result<(), Problem> {
        let refuse = |key, text| Err(section.problem(key, None, text));
        if board.devices.iter().any(|d| d.name == FIELD) {
            let text = format!(
                "the board file has a device {FIELD}, but the service needs this name in the board module. Give the device another name"
            );
            return refuse("", text);
        }
        let Self::Battery {
            monitor,
            low_mv,
            enough_mv,
        } = self
        else {
            return Ok(());
        };
        let mut voltages = board.devices.iter().filter(|d| d.kind == "VoltageInput");
        let Some(device) = voltages.clone().find(|d| d.name == *monitor) else {
            let known: Vec<_> = voltages.by_ref().map(|d| d.name.as_str()).collect();
            let there = match known[..] {
                [] => "It has none yet".into(),
                _ => format!("Use one of: {}", known.join(", ")),
            };
            let text = format!(
                "{MONITOR} has to be the name of a device in the board file with the driver auris-adc-voltage. {there}"
            );
            return refuse(MONITOR, text);
        };
        // 0 for both means that there are none.
        let ohms = |key| {
            let field = device.fields.iter().find(|(name, _)| *name == key);
            field.and_then(|(_, ohms)| ohms.parse().ok()).unwrap_or(0)
        };
        let (upper, lower): (u64, u64) = (ohms(UPPER), ohms(LOWER).max(1));
        let [least, most] = ON_THE_PIN.map(|mv| mv * (upper + lower));
        let (least, most) = (least.div_ceil(lower), most / lower);
        for (key, mv) in [(LOW, low_mv), (ENOUGH, enough_mv)] {
            if !(least..=most).contains(&u64::from(*mv)) {
                let text = format!(
                    "{monitor} can measure only {least} to {most} mV with its resistors, so {key} = {mv} would never be seen. Change the limit, or the resistors in the board file"
                );
                return refuse(key, text);
            }
        }
        let calibrated =
            |(key, value): &(&str, String)| *key == CALIBRATION && value.contains("Some");
        if !device.fields.iter().any(calibrated) {
            let text = format!(
                "{monitor} has no {CALIBRATION} in the board file, so its voltage can be about 10 % off, and the service may say that there is enough when there is not. Calibrate each board, or set both limits that much higher"
            );
            warnings.push(section.problem(MONITOR, None, text));
        }
        Ok(())
    }
}
