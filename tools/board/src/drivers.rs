//! What each driver needs from the board. The drivers are in the folder drivers/, and `auris::wiring`
//! connects them to the chip. Only `auris-i2c-device` is none: it hands out the bus, for any device
//! whose driver the program brings. The metadata of each package says what it binds as well, for
//! those who read only the package, and a test keeps the two the same.

pub struct Driver {
    pub name: &'static str,
    pub chips: &'static [&'static str],
    /// In `auris::wiring`.
    pub kind: &'static str,
    /// The one thing that it is bound to, and its name.
    pub bind: (&'static str, Bind),
    pub settings: &'static [(&'static str, Setting)],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bind {
    /// Takes the setting `pull`.
    Input,
    /// Starts switched off, so it depends on `active_low`.
    Output,
    Analog,
    /// A bus of this type, which devices with different addresses share.
    Bus(&'static str),
}

/// `false`, `None` or this value if it is not in the file.
#[derive(Clone, Copy)]
pub enum Setting {
    Flag,
    Number {
        default: u32,
        max: u32,
    },
    /// The path of a file, from the folder of the project.
    Calibration,
    /// 7 bits, without the addresses that I2C reserves. Has to be there.
    I2cAddress {
        /// The one address that works, if there is only one.
        only: Option<u32>,
    },
}

/// Of `Bind::Input`, beside the settings of the driver.
pub const PULL: &str = "pull";
/// Counts for the one edge interrupt that a group of pins can have.
pub const EDGE: &str = "edge_interrupt";
pub const ADDRESS: &str = "address";
/// The two resistors that divide a voltage: the one above the pin, and the one to ground.
pub const UPPER: &str = "upper_ohms";
pub const LOWER: &str = "lower_ohms";
pub const CALIBRATION: &str = "calibration";
pub const ACTIVE_LOW: &str = "active_low";
/// Of a button.
pub const WAKE: &str = "wake";
/// Of `Bind::Output`, beside the settings of the driver.
pub const IN_SLEEP: &str = "in_sleep";

/// 0 for both resistors means that there are none.
const OHMS: Setting = Setting::Number {
    default: 0,
    max: 10_000_000,
};

const ESP32: &[&str] = &["esp32"];

pub const DRIVERS: &[Driver] = &[
    Driver {
        name: "auris-gpio-button",
        chips: ESP32,
        kind: "Button",
        bind: ("input", Bind::Input),
        settings: &[
            (ACTIVE_LOW, Setting::Flag),
            (
                "debounce_ms",
                Setting::Number {
                    default: 50,
                    max: 1000,
                },
            ),
            (
                "long_press_ms",
                Setting::Number {
                    default: 1000,
                    max: 60_000,
                },
            ),
            (WAKE, Setting::Flag),
            (EDGE, Setting::Flag),
        ],
    },
    Driver {
        name: "auris-gpio-led",
        chips: ESP32,
        kind: "Light",
        bind: ("output", Bind::Output),
        settings: &[(ACTIVE_LOW, Setting::Flag)],
    },
    Driver {
        name: "auris-mock-indicator",
        chips: ESP32,
        kind: "Indicator",
        bind: ("output", Bind::Output),
        settings: &[(ACTIVE_LOW, Setting::Flag)],
    },
    Driver {
        name: "auris-vl53l0x",
        chips: ESP32,
        kind: "DistanceSensor",
        bind: ("bus", Bind::Bus("i2c")),
        // After power-on it always answers here, and no driver changes that.
        settings: &[(ADDRESS, Setting::I2cAddress { only: Some(0x29) })],
    },
    Driver {
        name: "auris-i2c-device",
        chips: ESP32,
        kind: "I2cDevice",
        bind: ("bus", Bind::Bus("i2c")),
        settings: &[(ADDRESS, Setting::I2cAddress { only: None })],
    },
    Driver {
        name: "auris-adc-voltage",
        chips: ESP32,
        kind: "VoltageInput",
        bind: ("input", Bind::Analog),
        settings: &[
            (UPPER, OHMS),
            (LOWER, OHMS),
            (CALIBRATION, Setting::Calibration),
        ],
    },
];

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::*;
    use crate::{Binding, Kind, Package, Part};

    #[test]
    fn the_metadata_of_each_driver_package_agrees() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../drivers");
        let mut found = BTreeSet::from(["auris-i2c-device".to_owned()]);
        for package in fs::read_dir(folder).unwrap() {
            let file = package.unwrap().path().join("Cargo.toml");
            let text = fs::read_to_string(&file).unwrap();
            let name = file.display().to_string();
            let package = Package::read(&name, text).unwrap_or_else(|p| panic!("{p}"));
            let Kind::Driver { bind, .. } = package.kind else {
                panic!("{name} is no driver");
            };
            let driver = DRIVERS.iter().find(|d| d.name == package.name);
            let (key, needs) = driver.expect(&name).bind;
            let needs = match needs {
                Bind::Input => Part::Input,
                Bind::Output => Part::Output,
                Bind::Analog => Part::Analog,
                Bind::Bus("i2c") => Part::I2c,
                Bind::Bus(other) => panic!("the metadata has no word for the bus {other}"),
            };
            let needs = Binding {
                name: key.to_owned(),
                part: needs,
                exclusive: false,
                interrupt: false,
                optional: false,
            };
            assert_eq!(bind, [needs], "{name}");
            found.insert(package.name);
        }
        assert_eq!(found, DRIVERS.iter().map(|d| d.name.to_owned()).collect());
    }
}
