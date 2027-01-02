//! Writes the board module.

use std::fmt::Write;

use auris_clock::{TimeOfDay, Times};

use crate::{
    Board, Device, Outside, Power, Sleep,
    check::{BITS, Bus, I2C_BUS},
    drivers::{I2C, SPI, UART},
    power::FIELD,
};

/// `file` is the path of the board file, for comments. The code only names the `auris` package.
pub fn code(board: &Board, file: &str) -> String {
    let mut fields = String::new();
    let mut buses = String::new();
    let mut values = String::new();
    let mut modules = String::new();
    let line = |line: Option<usize>| line.map(|n| format!(" (line {n})")).unwrap_or_default();
    for bus in &board.buses {
        let name = &bus.name;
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
        let name = &device.name;
        let kind = match device.outside {
            Some(_) => format!("self::{name}::Device"),
            None => format!("::auris::wiring::{}", device.kind),
        };
        let place = format!(
            "For {}, on {}{}.",
            device.driver,
            device.place,
            line(device.line)
        );
        let _ = write!(
            fields,
            "
    /// {place}
    pub {name}: {kind},"
        );
        let value = match &device.outside {
            Some(outside) => {
                modules += &outside_module(name, &place, outside);
                new_outside(name, outside)
            }
            None => new(device, 16),
        };
        let _ = write!(values, "\n            {name}: {value},");
    }
    let mut answer = String::new();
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
    let (mut sleep, mut schedule) = (String::new(), String::new());
    if let Some(found) = &board.sleep {
        let every = u64::from(found.wake_every_seconds.unwrap_or(0)) * 1_000_000;
        let [buttons_high, buttons_low] = &found.buttons;
        let all = [
            &found.high,
            &found.low,
            &found.keep,
            buttons_high,
            buttons_low,
        ];
        let [high, low, keep, buttons_high, buttons_low] = all.map(|pins| Sleep::bits(pins));
        let _ = write!(
            sleep,
            "
        // In microseconds. The others have one bit for each GPIO.
        static SLEEP: ::auris::sleep::__Settings = ::auris::sleep::__Settings {{
            wake_every: {every},
            high: {high:#x},
            low: {low:#x},
            keep: {keep:#x},
            buttons_high: {buttons_high:#x},
            buttons_low: {buttons_low:#x},
            light: {},
            light_when_off: {},
            // In milliseconds, or 0.
            after: {},
            timed_wake_is_use: {},
        }};
        ::auris::sleep::__set_up(&SLEEP);",
            found.light,
            found.light_when_off,
            found.after_seconds.unwrap_or(0) * 1000,
            found.timed_wake_is_use
        );
        if !found.times.is_empty() {
            schedule = times(&found.times);
        }
        if found.is_by_itself() {
            // After the clock, because it asks for the time.
            schedule += "\n        ::auris::sleep::__by_itself();";
        }
    }
    let mut clock = String::new();
    if let Some(found) = &board.clock {
        let (some, none) = (
            "::core::option::Option::Some",
            "::core::option::Option::None",
        );
        let zone = match &found.time_zone {
            Some(line) => format!("{some}(const {{ ::auris::clock::Zone::new({line:?}) }})"),
            None => none.to_owned(),
        };
        let _ = write!(clock, "\n        ::auris::clock::__set_up({zone});");
    }
    let (pins, devices) = (pins(board), devices(board));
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
        }}{sleep}{clock}{schedule}{buses}
        ::core::option::Option::Some(Self {{{values}
        }})
    }}
}}
{answer}{pins}{devices}{modules}"
    )
}

/// The pins that the board file names, and the command of the shell that shows them. Both cost nothing in a
/// program that does not use them.
fn pins(board: &Board) -> String {
    let buses = board.buses.iter().flat_map(|bus| {
        let name = &bus.name;
        bus.pins
            .iter()
            .map(move |(key, pin)| (format!("{name} {key}"), *pin))
    });
    let devices = board.devices.iter().flat_map(|device| {
        let (name, one) = (&device.name, device.pins.len() == 1);
        device.pins.iter().map(move |(key, pin)| {
            let name = if one {
                name.clone()
            } else {
                format!("{name} {key}")
            };
            (name, *pin)
        })
    });
    let list: String = buses
        .chain(devices)
        .map(|(name, pin)| format!("\n    ({name:?}, {pin}),"))
        .collect();
    // shortcut: a device with a driver from a package that is named `pins` clashes with the command. Refuse
    // the name in the checks if somebody has one.
    format!(
        "
/// The pins that the board file names, with their numbers.
#[allow(dead_code)]
pub const PINS: &[(&str, u8)] = &[{list}
];

::auris::__if_shell! {{
    /// Shows the pins of the board file, and changes none
    #[allow(dead_code)]
    #[::auris::command]
    pub fn pins(_: &::auris::ThreadCx, out: &mut ::auris::shell::Out) -> ::auris::shell::Result {{
        ::auris::shell::__pins(out, PINS)
    }}
}}
"
    )
}

/// What `auris::tree!` shows in `/dev`. It is only text, and costs nothing in a program without the tree.
fn devices(board: &Board) -> String {
    let mut list = String::new();
    let mut numbers = Vec::new();
    for device in &board.devices {
        let buses = device.place.split(", ").filter(|p| !p.starts_with("GPIO"));
        let mut places: Vec<_> = buses.map(str::to_owned).collect();
        for (key, pin) in &device.pins {
            places.push(match device.pins.len() {
                1 => format!("GPIO{pin}"),
                _ => format!("{key} GPIO{pin}"),
            });
            numbers.push((*pin, &device.name));
        }
        let class = device.class.as_deref().unwrap_or("not known");
        let _ = write!(
            list,
            "\n        {:?}: {:?}, {class:?}, {:?};",
            device.name,
            device.driver,
            places.join(", ")
        );
    }
    numbers.sort();
    for (pin, name) in numbers {
        let _ = write!(list, "\n        gpio {pin} => {name:?};");
    }
    format!(
        "
::auris::__if_shell! {{
    // Each device with its driver, its class and where it is connected, and then the device of each pin.
    ::auris::__devices! {{{list}
    }}
}}
"
    )
}

/// Hands the times of day over.
fn times(times: &Times) -> String {
    let new = |time: TimeOfDay| {
        let (hour, minute) = (time.hour(), time.minute());
        format!("::auris::clock::TimeOfDay::new({hour}, {minute})")
    };
    let wake_at: Vec<_> = times.wake_at.into_iter().flatten().map(new).collect();
    let off_on = match times.off_on {
        Some((off, on)) => format!("::core::option::Option::Some(({}, {}))", new(off), new(on)),
        None => "::core::option::Option::None".to_owned(),
    };
    format!(
        "
        ::auris::sleep::__set_times(&[{}], {off_on});",
        wake_at.join(", ")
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

/// Makes the pins and buses of a device whose driver is a package.
fn new_outside(name: &str, outside: &Outside) -> String {
    let mut code = format!("self::{name}::Device {{");
    for wire in &outside.wires {
        let _ = write!(code, "\n                {}: {},", wire.name, wire.value);
    }
    code + "\n            }"
}

/// The module of a device whose driver is a package. It makes the driver, and hides which one it is.
fn outside_module(name: &str, place: &str, outside: &Outside) -> String {
    let crate_name = &outside.crate_name;
    let driver = format!("::{crate_name}::{}", outside.device);
    let mut own = String::new();
    // Of the driver, in a thread and in a task.
    let (mut types, mut task_types) = (String::new(), String::new());
    let (mut bind, mut task_bind) = (String::new(), String::new());
    for wire in &outside.wires {
        let (key, kind) = (&wire.name, wire.kind);
        let _ = write!(own, "\n        pub(super) {key}: ::auris::wiring::{kind},");
        if kind == I2C_BUS {
            types += "\n        ::auris::device::InThread<::auris::wiring::ThreadBus<'a>>,";
            task_types += "\n                    ::auris::wiring::TaskBus,";
            let _ = write!(
                bind,
                "\n                    {key}: ::auris::device::InThread(self.{key}.in_thread(cx)),"
            );
            let _ = write!(
                task_bind,
                "\n                        {key}: ::auris::wiring::TaskBus::__new(self.{key}),"
            );
        } else if kind == BITS {
            types += "\n        ::auris::wiring::ThreadBits<'a>,";
            task_types += "\n                    ::auris::wiring::TaskBits<'a>,";
            let _ = write!(
                bind,
                "\n                    {key}: self.{key}.in_thread(cx),"
            );
            let _ = write!(
                task_bind,
                "\n                        {key}: ::auris::wiring::TaskBits::__new(&mut self.{key}),"
            );
        } else {
            let _ = write!(types, "\n        &'a mut ::auris::wiring::{kind},");
            let _ = write!(
                task_types,
                "\n                    &'a mut ::auris::wiring::{kind},"
            );
            let _ = write!(bind, "\n                    {key}: &mut self.{key},");
            let _ = write!(
                task_bind,
                "\n                        {key}: &mut self.{key},"
            );
        }
    }
    let sizes = |indent: usize| {
        let sizes = outside.sizes.iter();
        sizes
            .map(|size| format!("\n{:indent$}{size},", ""))
            .collect::<String>()
    };
    let (sizes, task_sizes) = (sizes(8), sizes(20));
    let options = |indent: usize| {
        let mut code = String::new();
        for (key, value) in &outside.options {
            let _ = write!(code, "\n{:indent$}{key}: {value},", "");
        }
        if !code.is_empty() {
            let _ = write!(code, "\n{:1$}", "", indent - 4);
        }
        code
    };
    let (options, task_options) = (options(20), options(24));
    let traits = outside.given.traits.iter();
    let traits: Vec<_> = traits.map(|t| format!("::auris::device::{t}")).collect();
    let traits = traits.join(" + ");
    let around = |driver: &str| match outside.given.with {
        Some(with) => format!("::auris::device::{with}({driver})"),
        None => driver.to_owned(),
    };
    let in_thread = around("self.part_in_thread(cx)");
    let in_task = around("driver");
    format!(
        "
/// {place}
#[allow(dead_code)]
pub mod {name} {{
    /// What the driver is connected to.
    #[derive(Debug)]
    pub struct Device {{{own}
    }}

    /// The driver itself, in a thread.
    pub type Part<'a> = {driver}<{types}
        ::auris::device::InThread<::auris::wiring::ThreadClock<'a>>,{sizes}
    >;

    impl Device {{
        /// The device for this thread, with what its class has and nothing of its part. Each call
        /// starts with a new driver, so call it once and keep the result.
        pub fn in_thread<'a>(
            &'a mut self,
            cx: &'a ::auris::ThreadCx,
        ) -> impl {traits} + use<'a> {{
            {in_thread}
        }}

        /// The driver itself, with all that only this part has. A program that uses it depends on the
        /// part.
        pub fn part_in_thread<'a>(&'a mut self, cx: &'a ::auris::ThreadCx) -> Part<'a> {{
            {driver}::new(
                ::{crate_name}::Bind {{{bind}
                }},
                ::auris::device::InThread(::auris::wiring::ThreadClock::new(cx)),
                ::{crate_name}::Options {{{options}}},
            )
        }}

        ::auris::__if_async! {{
            /// As `in_thread`, for an async task.
            pub fn in_task<'a>(&'a mut self) -> impl {traits} + use<'a> {{
                let driver: {driver}<{task_types}
                    ::auris::wiring::TaskClock,{task_sizes}
                > = {driver}::new(
                    ::{crate_name}::Bind {{{task_bind}
                    }},
                    ::auris::wiring::TaskClock::__new(),
                    ::{crate_name}::Options {{{task_options}}},
                );
                {in_task}
            }}
        }}
    }}
}}
"
    )
}
