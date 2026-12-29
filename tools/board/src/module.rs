//! Writes the board module.

mod actuator;

use std::fmt::Write;

use crate::{
    Board, Device, Power,
    check::Bus,
    drivers::{I2C, SPI, UART},
    power::FIELD,
};

/// `file` is the path of the board file, for comments. The code only names the `auris` package.
pub fn code(board: &Board, file: &str) -> String {
    let mut actuators = actuator::Actuators::default();
    let mut fields = String::new();
    let mut buses = String::new();
    let mut values = String::new();
    let line = |line: Option<usize>| line.map(|n| format!(" (line {n})")).unwrap_or_default();
    for bus in &board.buses {
        let name = &bus.name;
        if let Some(device) = board
            .devices
            .iter()
            .find(|d| d.actuator.as_ref().and_then(|a| a.uart.as_ref()) == Some(name))
        {
            let _ = write!(
                fields,
                "\n    /// Dedicated driver UART on {name}.\n    pub {}_uart: ::auris::wiring::Uart,",
                device.name
            );
            buses += &new_bus(bus);
            let _ = write!(values, "\n            {}_uart: {name},", device.name);
            continue;
        }
        let kind = match bus.kind {
            I2C => "I2cBus",
            UART => "Uart",
            SPI => "SpiBus",
            _ => "OneWire",
        };
        let pins = bus.pins.iter();
        let pins: Vec<_> = pins
            .map(|(key, pin)| format!("{} on GPIO{pin}", key.to_uppercase()))
            .collect();
        let _ = write!(
            fields,
            "
    /// {}{}.
    pub {name}: ::auris::wiring::{kind},",
            pins.join(", "),
            line(bus.line)
        );
        buses += &new_bus(bus);
        let _ = write!(values, "\n            {name},");
    }
    let (source, taken) = match &board.power {
        None => (None, None),
        Some(Power::Mains) => (Some("Mains"), None),
        Some(Power::Battery { monitor, .. }) => (Some("Battery"), Some(monitor)),
    };
    let (free, taken): (Vec<_>, Vec<_>) = board
        .devices
        .iter()
        .partition(|device| Some(&device.name) != taken);
    for device in free {
        if let Some(actuator) = &device.actuator {
            actuators.add(device, actuator, board.background, &mut fields, &mut values);
            continue;
        }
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
        let _ = write!(values, "\n            {name}: {},", new(device, 16));
    }
    let mut answer = actuators.finish();
    if let Some(source) = source {
        let place = match taken[..] {
            [device] => format!(
                ", measured by {} on {}{}",
                device.name,
                device.place,
                line(device.line)
            ),
            _ => String::new(),
        };
        let _ = write!(
            fields,
            "
    /// The power service{place}.
    pub {FIELD}: ::auris::power::{source},"
        );
        let _ = write!(
            values,
            "\n            {FIELD}: ::auris::power::{source}::new("
        );
        if let (
            Some(Power::Battery {
                low_mv, enough_mv, ..
            }),
            [device],
        ) = (&board.power, &taken[..])
        {
            let _ = write!(
                values,
                "
                // monitor
                {},
                // low_mv
                {low_mv},
                // enough_mv
                {enough_mv},
            ",
                new(device, 20)
            );
        }
        values += "),";
        let _ = write!(
            answer,
            "
/// Whether there is enough power, for example for an update. Any thread may ask, and gets the answer
/// at once.
#[allow(dead_code)]
pub fn enough_power() -> bool {{
    ::auris::power::{source}::is_enough()
}}
"
        );
    }
    format!(
        "/// Everything that is connected to the chip. Made from {file:?}.
#[allow(dead_code)]
pub struct Board {{{fields}
}}

impl Board {{
    /// Sets up the pins, with every output switched off, and hands out the board. Only the first
    /// call gets it. The pins of I2C, SPI, 1-Wire and analog inputs are set up at their first use.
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
{answer}"
    )
}

/// Makes the bus, before the devices that use it.
fn new_bus(bus: &Bus) -> String {
    let name = &bus.name;
    // Such as 0 for i2c0.
    let number = name
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or("0");
    if let (I2C, [(_, sda), (_, scl)], Some((hz, _))) = (bus.kind, &bus.pins[..], bus.speed) {
        return format!(
            "
        let {name} = const {{
            let (sda, scl) = (::auris::wiring::__pin({sda}), ::auris::wiring::__pin({scl}));
            ::auris::wiring::__i2c_bus({number}, sda, scl, {hz})
        }};"
        );
    }
    // Not a constant for a UART: its line has to be high from the start, or the device at the other
    // end sees bytes.
    let (function, start, end, indent) = match bus.kind {
        UART => ("__uart", "", ";", 12),
        SPI => ("__spi_bus", "const {\n            ", "\n        };", 16),
        _ => ("__one_wire", "const {\n            ", "\n        };", 16),
    };
    let mut code = format!("\n        let {name} = {start}::auris::wiring::{function}(");
    let number = [("number", number.to_owned())];
    for (key, value) in number.iter().chain(&bus.fields) {
        let _ = write!(code, "\n{:indent$}// {key}\n{:indent$}{value},", "", "");
    }
    let _ = write!(code, "\n{:1$})", "", indent - 4);
    code + end
}

/// Makes the device, with its settings this far to the right.
fn new(device: &Device, indent: usize) -> String {
    let mut code = format!("::auris::wiring::{}::new(", device.kind);
    for (key, value) in &device.fields {
        let _ = write!(code, "\n{:indent$}// {key}\n{:indent$}{value},", "", "");
    }
    let _ = write!(code, "\n{:1$})", "", indent - 4);
    code
}
