//! Writes the board module.

use std::fmt::Write;

use auris_clock::{TimeOfDay, Times};

use crate::{Board, Device, Power, Sleep, power::FIELD};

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
        }};
        ::auris::sleep::__set_up(&SLEEP);",
            found.light,
            found.light_when_off,
            found.after_seconds.unwrap_or(0) * 1000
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
        }}{sleep}{clock}{schedule}{buses}
        ::core::option::Option::Some(Self {{{values}
        }})
    }}
}}
{answer}"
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

/// Makes the device, with its settings this far to the right.
fn new(device: &Device, indent: usize) -> String {
    let mut code = format!("::auris::wiring::{}::new(", device.kind);
    for (key, value) in &device.fields {
        let _ = write!(code, "\n{:indent$}// {key}\n{:indent$}{value},", "", "");
    }
    let _ = write!(code, "\n{:1$})", "", indent - 4);
    code
}
