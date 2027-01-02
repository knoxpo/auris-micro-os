//! The call that a board module makes for the driver of a package, as a small library of its own. `auris
//! publish` compiles it, so that a driver that does not fit its Cargo.toml is noticed by its author.

use std::fmt::Write;

use crate::{
    classes::CLASSES,
    package::{Choice, Kind, Package, Part, camel},
};

impl Package {
    /// The code, for a package that Rust code calls `crate_name`. None for everything that is not a driver
    /// of version 2 of the driver interface. Each option has its default or its first value.
    pub fn board_module_check(&self, crate_name: &str) -> Option<String> {
        let Kind::Driver {
            bind,
            module: Some(module),
            ..
        } = &self.kind
        else {
            return None;
        };
        let mut parameters = String::new();
        let mut wires = String::new();
        let mut options = String::new();
        for binding in bind {
            let name = &binding.name;
            let (bound, address) = match binding.part {
                Part::Input => ("::embedded_hal::digital::InputPin", None),
                Part::Output => ("::embedded_hal::digital::OutputPin", None),
                Part::Pwm => ("::embedded_hal::pwm::SetDutyCycle", None),
                Part::Bits => ("::auris_device::bit_output::BitOutput", None),
                Part::I2c => ("::embedded_hal_async::i2c::I2c", binding.addresses.first()),
                Part::Analog | Part::Uart | Part::OneWire => return None,
            };
            let _ = write!(parameters, "\n    {name}: impl {bound},");
            let _ = write!(wires, " {name},");
            if let Some(address) = address {
                let _ = write!(options, " address: {address:#04x},");
            }
        }
        // The bindings and the clock.
        let mut types = "_, ".repeat(bind.len()) + "_";
        for (key, choice) in &module.options {
            let value = match choice {
                Choice::Flag { default } => default.to_string(),
                Choice::OneOf { values, default } => {
                    let word = default.as_ref().or(values.first())?;
                    format!("::{crate_name}::{}::{}", camel(key), camel(word))
                }
                Choice::Number { min, default, .. } => default.unwrap_or(*min).to_string(),
                Choice::OneNumberOf { values, default } => {
                    default.or(values.first().copied())?.to_string()
                }
                Choice::Size { min, default, .. } => {
                    let _ = write!(types, ", {}", default.unwrap_or(*min));
                    continue;
                }
            };
            let _ = write!(options, " {key}: {value},");
        }
        let provides: Vec<_> = self.provides.iter().map(ToString::to_string).collect();
        let traits = CLASSES.give(&provides, None).map(|given| given.traits);
        let traits: Vec<_> = traits
            .unwrap_or_default()
            .iter()
            .map(|t| {
                let t = t.replace("::auris::device", "::auris_device");
                format!("::auris_device::{t}")
            })
            .collect();
        let (result, last) = match traits.is_empty() {
            true => (String::new(), "let _ = __driver;"),
            false => (format!(" -> impl {}", traits.join(" + ")), "__driver"),
        };
        // The names with __ are none that a binding can have, because that starts with a letter.
        let device = &module.device;
        Some(format!(
            "#![no_std]
pub fn board_module({parameters}
    __clock: impl ::embedded_hal_async::delay::DelayNs + ::auris_device::Clock,
){result} {{
    let __driver: ::{crate_name}::{device}<{types}> = ::{crate_name}::{device}::new(
        ::{crate_name}::Bind {{{wires} }},
        __clock,
        ::{crate_name}::Options {{{options} }},
    );
    {last}
}}
"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_has_every_binding_size_option_and_class() {
        let manifest = r#"
[package]
name = "acme-x"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Strip"
provides = ["light.strip.v1", "light.laser.v1"]
stack_bytes = 0
heap = false
[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x40, 0x41]
[package.metadata.auris.bind.enable]
type = "gpio-output"
[package.metadata.auris.bind.clock]
type = "gpio-output"
[package.metadata.auris.options.leds]
type = "size"
min = 1
max = 300
default = 60
[package.metadata.auris.options.order]
type = "choice"
values = ["red-first", "green-first"]
[package.metadata.auris.options.exposure_ms]
type = "number"
one_of = [25, 50]
"#;
        let package = Package::read("Cargo.toml", manifest.into()).unwrap();
        let code = package.board_module_check("acme_x").unwrap();
        for part in [
            "bus: impl ::embedded_hal_async::i2c::I2c,",
            "enable: impl ::embedded_hal::digital::OutputPin,",
            "::acme_x::Strip<_, _, _, _, 60>",
            "\n    clock: impl ::embedded_hal::digital::OutputPin,",
            "\n    __clock: impl ::embedded_hal_async::delay::DelayNs",
            "::acme_x::Bind { bus, enable, clock, }",
            "address: 0x40, order: ::acme_x::Order::RedFirst, exposure_ms: 25,",
            "-> impl ::auris_device::light::v1::Lights<Value = ::auris_device::light::v1::Rgb> {",
        ] {
            assert!(code.contains(part), "{part}\n{code}");
        }
        assert!(!code.contains("laser"), "{code}");
    }
}
