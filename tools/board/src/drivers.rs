//! What each driver needs from the board. The drivers themselves do not exist yet. Until then
//! the board module hands out what would be passed to them. `auris-i2c-device` stays like that: it is
//! for any device whose driver the program brings. Once drivers are packages, this comes from the
//! metadata of the package.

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

/// `false` or this value if it is not in the file.
#[derive(Clone, Copy)]
pub enum Setting {
    Flag,
    Number {
        default: u32,
        max: u32,
    },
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
pub const ACTIVE_LOW: &str = "active_low";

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
            ("wake", Setting::Flag),
            (EDGE, Setting::Flag),
        ],
    },
    Driver {
        name: "auris-gpio-led",
        chips: ESP32,
        kind: "Switch",
        bind: ("output", Bind::Output),
        settings: &[(ACTIVE_LOW, Setting::Flag)],
    },
    Driver {
        name: "auris-mock-indicator",
        chips: ESP32,
        kind: "Switch",
        bind: ("output", Bind::Output),
        settings: &[(ACTIVE_LOW, Setting::Flag)],
    },
    Driver {
        name: "auris-vl53l0x",
        chips: ESP32,
        kind: "I2cDevice",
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
        kind: "AnalogInput",
        bind: ("input", Bind::Analog),
        settings: &[],
    },
];
