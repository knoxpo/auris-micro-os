//! The target files: what a module has, and the faults of its chip.

use std::ops::RangeInclusive;

use crate::{
    Problem,
    drivers::ONE_WIRE,
    toml::{File, Section},
};

#[derive(Debug)]
pub struct Target {
    pub id: String,
    pub chip: String,
    pub minimum_revision: String,
    /// As in the file, such as 4MB.
    pub flash_size: String,
    pub flash_kib: u32,
    pub pins: Pins,
    pub buses: Vec<BusPort>,
    pub shared: Shared,
}

/// GPIO numbers.
#[derive(Debug)]
pub struct Pins {
    pub available: Vec<u8>,
    pub input_only: Vec<u8>,
    pub flash: Vec<u8>,
    pub console: Vec<u8>,
    pub adc1: Vec<u8>,
    pub adc2: Vec<u8>,
    pub adc_glitch: Vec<u8>,
    /// First and last pin of each group in which only one pin can use edge interrupts.
    pub edge_groups: Vec<[u8; 2]>,
    /// Pins that can wake the chip from deep sleep.
    pub deep_sleep_wake: Vec<u8>,
    /// Pins whose output can keep its level in deep sleep.
    pub deep_sleep_hold: Vec<u8>,
    /// With what the pin decides at a reset.
    pub strapping: Vec<(u8, String)>,
}

/// A part of the chip that drives a bus.
#[derive(Debug)]
pub struct BusPort {
    pub name: String,
    pub kind: String,
    /// `None` for a bus that has only one speed.
    pub frequency_hz: Option<RangeInclusive<u32>>,
}

/// How many devices can use a part of the chip that has several outputs or inputs.
#[derive(Debug)]
pub struct Shared {
    pub pwm_outputs: usize,
    /// Different ones, for all outputs together.
    pub pwm_frequencies: usize,
    pub pulse_inputs: usize,
    pub bit_outputs: usize,
}

/// Reads a size such as 4MB or 512KB.
pub fn flash_kib(size: &str) -> Option<u32> {
    let (number, unit) = size.split_at_checked(size.len().checked_sub(2)?)?;
    let unit = match unit {
        "KB" => 1,
        "MB" => 1024,
        _ => return None,
    };
    number.parse::<u32>().ok()?.checked_mul(unit)
}

impl Target {
    /// What Rust calls the chip.
    pub fn triple(&self) -> &'static str {
        // The only chip so far. A test compares it with that of `auris build`.
        "xtensa-esp32-none-elf"
    }

    pub fn read(id: &str, text: &str) -> Result<Self, Problem> {
        let file = File::parse(&format!("targets/{id}.toml"), text.to_owned())?;
        let root = file.root();
        root.only(&["schema", "target", "pins", "buses", "shared"])?;
        let target = root.table("target")?;
        target.only(&[
            "name",
            "chip",
            "minimum_revision",
            "flash_size",
            "crystal_mhz",
            "cores",
        ])?;
        target.text("name")?;
        target.number("crystal_mhz", 1..=1000)?;
        target.number("cores", 1..=16)?;
        let flash_size = target.text("flash_size")?;
        let flash_kib = flash_kib(flash_size).ok_or_else(|| {
            let text = format!("flash_size is {flash_size}. Write it like 4MB or 512KB");
            target.problem("flash_size", None, text)
        })?;
        Ok(Self {
            id: id.into(),
            chip: target.text("chip")?.into(),
            minimum_revision: target.text("minimum_revision")?.into(),
            flash_size: flash_size.into(),
            flash_kib,
            pins: pins(&root.table("pins")?)?,
            buses: buses(&root.table("buses")?)?,
            shared: shared(&root.table("shared")?)?,
        })
    }
}

fn pins(section: &Section) -> Result<Pins, Problem> {
    section.only(&[
        "available",
        "input_only",
        "flash",
        "console",
        "adc1",
        "adc2",
        "adc_glitch",
        "edge_groups",
        "deep_sleep_wake",
        "deep_sleep_hold",
        "strapping",
    ])?;
    let available = section.pins("available")?;
    let known = |pin: &u8| available.contains(pin);
    let some = |key: &str| {
        let pins = section.pins(key)?;
        match pins.iter().find(|pin| !known(pin)) {
            None => Ok(pins),
            Some(pin) => {
                let text = format!("{key} has GPIO{pin}, which is not in available");
                Err(section.problem(key, None, text))
            }
        }
    };
    let table = section.table("strapping")?;
    let strapping = table.keys().map(|key| match key.parse() {
        Ok(pin) if known(&pin) => Ok((pin, table.text(key)?.to_owned())),
        _ => {
            let text = format!("strapping has {key}, which is not in available");
            Err(table.problem(key, None, text))
        }
    });
    Ok(Pins {
        input_only: some("input_only")?,
        flash: some("flash")?,
        console: some("console")?,
        adc1: some("adc1")?,
        adc2: some("adc2")?,
        adc_glitch: some("adc_glitch")?,
        deep_sleep_wake: some("deep_sleep_wake")?,
        deep_sleep_hold: some("deep_sleep_hold")?,
        edge_groups: section.pin_ranges("edge_groups")?,
        strapping: strapping.collect::<Result<_, _>>()?,
        available,
    })
}

fn buses(section: &Section) -> Result<Vec<BusPort>, Problem> {
    let bus = |name: &str| {
        let bus = section.table(name)?;
        let kind = bus.text("type")?;
        let frequency_hz = if kind == ONE_WIRE {
            bus.only(&["type"])?;
            None
        } else {
            bus.only(&["type", "min_frequency_hz", "max_frequency_hz"])?;
            let number = |key| bus.number(key, 1..=u32::MAX);
            Some(number("min_frequency_hz")?..=number("max_frequency_hz")?)
        };
        Ok(BusPort {
            name: name.into(),
            kind: kind.into(),
            frequency_hz,
        })
    };
    section.keys().map(bus).collect()
}

fn shared(section: &Section) -> Result<Shared, Problem> {
    section.only(&[
        "pwm_outputs",
        "pwm_frequencies",
        "pulse_inputs",
        "bit_outputs",
    ])?;
    let count = |key| Ok(section.number(key, 0..=64)? as usize);
    Ok(Shared {
        pwm_outputs: count("pwm_outputs")?,
        pwm_frequencies: count("pwm_frequencies")?,
        pulse_inputs: count("pulse_inputs")?,
        bit_outputs: count("bit_outputs")?,
    })
}
