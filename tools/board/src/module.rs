//! Writes the board module.

use std::fmt::Write;

use crate::Board;

/// `file` is the path of the board file, for comments. The code only names the `auris` package.
pub fn code(board: &Board, file: &str) -> String {
    let mut fields = String::new();
    let mut buses = String::new();
    let mut values = String::new();
    let line = |line: Option<usize>| line.map(|n| format!(" (line {n})")).unwrap_or_default();
    for bus in &board.buses {
        let (name, sda, scl) = (&bus.name, bus.sda, bus.scl);
        // Such as 0 for i2c0.
        let number = name
            .rsplit(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or("0");
        let _ = write!(
            fields,
            "
    /// SDA on GPIO{sda}, SCL on GPIO{scl}{}.
    pub {name}: ::auris::wiring::I2cBus,",
            line(bus.line)
        );
        let _ = write!(
            buses,
            "
        let {name} = const {{
            let (sda, scl) = (::auris::wiring::__pin({sda}), ::auris::wiring::__pin({scl}));
            ::auris::wiring::__i2c_bus({number}, sda, scl, {})
        }};",
            bus.frequency_hz
        );
        let _ = write!(values, "\n            {name},");
    }
    for device in &board.devices {
        let (name, kind) = (&device.name, device.kind);
        let _ = write!(
            fields,
            "
    /// For {}, on {}{}.
    pub {name}: ::auris::wiring::{kind},",
            device.driver,
            device.place,
            line(device.line)
        );
        let _ = write!(
            values,
            "\n            {name}: ::auris::wiring::{kind}::new("
        );
        for (key, value) in &device.fields {
            let _ = write!(
                values,
                "\n                // {key}\n                {value},"
            );
        }
        values += "\n            ),";
    }
    format!(
        "/// Everything that is connected to the chip. Made from {file:?}.
#[allow(dead_code)]
pub struct Board {{{fields}
}}

impl Board {{
    /// Sets up the pins, with every output switched off, and hands out the board. Only the first
    /// call gets it. The pins of buses and analog inputs are set up when they are first used.
    pub fn take() -> ::core::option::Option<Self> {{
        static TAKEN: ::core::sync::atomic::AtomicBool =
            ::core::sync::atomic::AtomicBool::new(false);
        if TAKEN.swap(true, ::core::sync::atomic::Ordering::AcqRel) {{
            return ::core::option::Option::None;
        }}{buses}
        ::core::option::Option::Some(Self {{{values}
        }})
    }}
}}
"
    )
}
