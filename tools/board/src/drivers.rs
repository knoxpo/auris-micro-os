//! What each driver needs from the board. The drivers are in the folder drivers/, and `auris::wiring`
//! connects them to the chip. Some are none: `auris-i2c-device` and `auris-spi-device` hand out the
//! bus, for any device whose driver the program brings, and `auris-pwm` and `auris-pulse-input` a
//! part of the chip. The metadata of each package says what it binds as well, for
//! those who read only the package, and a test keeps the two the same.

use std::ops::RangeInclusive;

pub struct Driver {
    pub name: &'static str,
    pub chips: &'static [&'static str],
    /// In `auris::wiring`.
    pub kind: &'static str,
    /// What it is bound to, with the name of each. A bus comes first.
    pub bind: &'static [(&'static str, Bind)],
    pub settings: &'static [(&'static str, Setting)],
    /// The interfaces of its type in `auris::wiring`.
    pub provides: &'static [&'static str],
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
    /// An output that is high while nobody talks to the device.
    ChipSelect,
    /// An output of the PWM. It also gets the number of an output and of a frequency.
    Pwm,
    /// An input of the pulse capture, and it gets its number. Takes the setting `pull`.
    Pulse,
}

pub const I2C: &str = "i2c";
pub const UART: &str = "uart";
pub const SPI: &str = "spi";
pub const ONE_WIRE: &str = "one-wire";

/// `false`, `None` or this value if it is not in the file.
#[derive(Clone, Copy)]
pub enum Setting {
    Flag,
    Number {
        default: u32,
        max: u32,
    },
    /// A number between these. Without a default, it has to be there.
    Range {
        default: Option<u32>,
        min: u32,
        max: u32,
    },
    /// The speed of the device, within that of its bus. Has to be there.
    BusFrequency,
    /// The path of a file, from the folder of the project.
    Calibration,
    /// 7 bits, without the addresses that I2C reserves. Has to be there.
    I2cAddress {
        /// The one address that works, if there is only one.
        only: Option<u32>,
    },
}

/// Of `Bind::Input` and `Bind::Pulse`, beside the settings of the driver.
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
pub const FREQUENCY: &str = "frequency_hz";

/// Both ends of what a PWM output can have.
pub const PWM_HZ: RangeInclusive<u32> = 10..=40_000;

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
        bind: &[("input", Bind::Input)],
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
        provides: &[],
    },
    Driver {
        name: "auris-gpio-led",
        chips: ESP32,
        kind: "Light",
        bind: &[("output", Bind::Output)],
        settings: &[(ACTIVE_LOW, Setting::Flag)],
        provides: &["light.v1"],
    },
    Driver {
        name: "auris-mock-indicator",
        chips: ESP32,
        kind: "Indicator",
        bind: &[("output", Bind::Output)],
        settings: &[(ACTIVE_LOW, Setting::Flag)],
        provides: &["light.v1"],
    },
    Driver {
        name: "auris-vl53l0x",
        chips: ESP32,
        kind: "DistanceSensor",
        bind: &[("bus", Bind::Bus(I2C))],
        // After power-on it always answers here, and no driver changes that.
        settings: &[(ADDRESS, Setting::I2cAddress { only: Some(0x29) })],
        provides: &[],
    },
    Driver {
        name: "auris-i2c-device",
        chips: ESP32,
        kind: "I2cDevice",
        bind: &[("bus", Bind::Bus(I2C))],
        settings: &[(ADDRESS, Setting::I2cAddress { only: None })],
        provides: &[],
    },
    Driver {
        name: "auris-adc-voltage",
        chips: ESP32,
        kind: "VoltageInput",
        bind: &[("input", Bind::Analog)],
        settings: &[
            (UPPER, OHMS),
            (LOWER, OHMS),
            (CALIBRATION, Setting::Calibration),
        ],
        provides: &[],
    },
    Driver {
        name: "auris-spi-device",
        chips: ESP32,
        kind: "SpiDevice",
        bind: &[("bus", Bind::Bus(SPI)), ("cs", Bind::ChipSelect)],
        settings: &[
            (FREQUENCY, Setting::BusFrequency),
            ("mode", Setting::Number { default: 0, max: 3 }),
        ],
        provides: &[],
    },
    Driver {
        name: "auris-ds18b20",
        chips: ESP32,
        kind: "TemperatureSensor",
        bind: &[("bus", Bind::Bus(ONE_WIRE))],
        settings: &[],
        provides: &[],
    },
    Driver {
        name: "auris-pwm",
        chips: ESP32,
        kind: "PwmOutput",
        bind: &[("output", Bind::Pwm)],
        settings: &[
            (
                FREQUENCY,
                Setting::Range {
                    default: None,
                    min: *PWM_HZ.start(),
                    max: *PWM_HZ.end(),
                },
            ),
            (ACTIVE_LOW, Setting::Flag),
        ],
        provides: &[],
    },
    Driver {
        name: "auris-pulse-input",
        chips: ESP32,
        kind: "PulseInput",
        bind: &[("input", Bind::Pulse)],
        settings: &[(
            "longest_us",
            Setting::Range {
                default: Some(20_000),
                min: 10,
                max: 98_000,
            },
        )],
        provides: &[],
    },
];

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::*;
    use crate::{Binding, Kind, Package, Part};

    /// They hand out a part of the chip, and `auris::wiring` has all of their code.
    const WITHOUT_PACKAGE: [&str; 4] = [
        "auris-i2c-device",
        "auris-spi-device",
        "auris-pwm",
        "auris-pulse-input",
    ];

    #[test]
    fn the_metadata_of_each_driver_package_agrees() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../drivers");
        let mut found = BTreeSet::from(WITHOUT_PACKAGE.map(str::to_owned));
        for package in fs::read_dir(folder).unwrap() {
            let package = package.unwrap();
            let file = package.path().join("Cargo.toml");
            let text = fs::read_to_string(&file).unwrap();
            let name = file.display().to_string();
            let package = Package::read(&name, text).unwrap_or_else(|p| panic!("{p}"));
            let Kind::Driver { bind, module, .. } = package.kind else {
                panic!("{name} is no driver");
            };
            // A board file finds these as those from outside this repository.
            if module.is_some() {
                assert!(!DRIVERS.iter().any(|d| d.name == package.name), "{name}");
                continue;
            }
            let driver = DRIVERS.iter().find(|d| d.name == package.name);
            let driver = driver.expect(&name);
            let provides: Vec<_> = package.provides.iter().map(|i| i.to_string()).collect();
            assert_eq!(provides, driver.provides, "{name}");
            let &[(key, needs)] = driver.bind else {
                panic!("{name} has several bindings");
            };
            let needs = match needs {
                Bind::Input => Part::Input,
                Bind::Output => Part::Output,
                Bind::Analog => Part::Analog,
                Bind::Bus(I2C) => Part::I2c,
                Bind::Bus(ONE_WIRE) => Part::OneWire,
                _ => panic!("the metadata has no word for what {name} needs"),
            };
            let needs = Binding {
                name: key.to_owned(),
                part: needs,
                exclusive: false,
                interrupt: false,
                optional: false,
                addresses: Vec::new(),
            };
            assert_eq!(bind, [needs], "{name}");
            found.insert(package.name);
        }
        assert_eq!(found, DRIVERS.iter().map(|d| d.name.to_owned()).collect());
    }
}
