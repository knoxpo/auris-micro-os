//! Devices whose driver is a package that the project names. Its Cargo.toml says what the board file has to
//! have. The rules are in proposals/device-classes.md.

use super::{Checker, Device, Later, Use, address, bindings, bus_name, code, short_name};
use crate::{
    Dependency, Problem,
    classes::{Given, Missing},
    drivers::{ACTIVE_LOW, ADDRESS, DRIVERS, FREQUENCY, I2C, PULL, PWM_HZ},
    package::{Choice, Kind, Package, Part, camel, list},
    toml::Section,
};

const CLASS: &str = "class";

/// How the board module makes the driver of a package.
#[derive(Debug)]
pub struct Outside {
    /// What Rust code calls the package.
    pub crate_name: String,
    /// The type of the driver in it.
    pub device: String,
    pub wires: Vec<Wire>,
    /// The sizes in the type of the driver.
    pub sizes: Vec<u32>,
    /// Name and value of the others, as Rust code.
    pub options: Vec<(String, String)>,
    pub given: Given,
}

/// What a driver gets for one binding.
#[derive(Debug)]
pub struct Wire {
    pub name: String,
    /// Such as `PwmOutput` in `auris::wiring`.
    pub kind: &'static str,
    /// Makes it, as Rust code.
    pub value: String,
}

impl Checker<'_> {
    /// Finds the package of this driver, with its name in Rust.
    fn package(&self, section: &Section, name: &str) -> Result<(String, Package), Problem> {
        let refuse = |code, text: String| -> Result<_, Problem> {
            Err(section.problem("driver", code, text))
        };
        let ask = self.sources.dependencies.expect("without it, nothing asks");
        let known = self.dependencies.get_or_init(|| ask(self.target));
        let known = match known {
            Ok(known) => known,
            Err(why) => {
                return refuse(
                    None,
                    format!(
                        "{name} is no driver of Auris itself, and the packages of the project cannot be found: {why}. If nothing has built this project yet, `auris build` does what is missing"
                    ),
                );
            }
        };
        let read = |found: &Dependency| Package::open(&found.manifest, self.sources.open);
        let mut same = known.iter().filter(|d| d.package == name);
        let Some(found) = same.next() else {
            let names = DRIVERS.iter().map(|d| d.name.to_owned());
            let others = known.iter().filter(|d| {
                let package = read(d).ok().flatten();
                package.is_some_and(|p| {
                    matches!(
                        p.kind,
                        Kind::Driver {
                            module: Some(_),
                            ..
                        }
                    )
                })
            });
            let names: Vec<_> = names.chain(others.map(|d| d.package.clone())).collect();
            return refuse(
                Some("HW-008"),
                format!(
                    "the project has no driver {name}. Add it with `auris add {name}`. It has: {}",
                    names.join(", ")
                ),
            );
        };
        if same.next().is_some() {
            return refuse(
                None,
                format!(
                    "the project has the package {name} twice, so it is not clear which one is meant. Keep one of them in Cargo.toml"
                ),
            );
        }
        let Some(package) = read(found)? else {
            return refuse(
                None,
                format!(
                    "the package {name} is no driver for Auris: its Cargo.toml has no [package.metadata.auris]"
                ),
            );
        };
        match &package.kind {
            Kind::Driver {
                module: Some(_), ..
            } => {}
            Kind::Driver { module: None, .. } => {
                return refuse(
                    None,
                    format!(
                        "the driver {name} was made for version 1 of the driver interface, and a board file needs version 2. Use a newer version of the package, or make the driver in the program"
                    ),
                );
            }
            _ => return refuse(None, format!("the package {name} is no driver")),
        }
        let chip = &self.target.chip;
        if !package.chips.is_empty() && !package.chips.contains(chip) {
            return refuse(
                Some("HW-008"),
                format!(
                    "the driver {name} does not support the chip {chip}, only: {}",
                    package.chips.join(", ")
                ),
            );
        }
        Ok((found.crate_name.clone(), package))
    }

    /// Reports everything that is wrong with the device, because after a change of the driver that is
    /// usually more than one setting.
    pub(super) fn outside(
        &mut self,
        section: &Section,
        name: String,
        driver: &str,
        buses: &[Section],
        later: &mut Later,
    ) -> Result<Device, Vec<Problem>> {
        let (crate_name, package) = self.package(section, driver).map_err(|p| vec![p])?;
        let Kind::Driver {
            bind: needs,
            module: Some(module),
            ..
        } = &package.kind
        else {
            unreachable!("`package` returns only such drivers");
        };
        let mut problems = Vec::new();
        let has = |part| needs.iter().any(|b| b.part == part);

        let mut known = vec!["driver", CLASS, "bind"];
        for (setting, wanted) in [
            (ADDRESS, has(Part::I2c)),
            (PULL, has(Part::Input)),
            (FREQUENCY, has(Part::Pwm)),
            (ACTIVE_LOW, has(Part::Pwm) || has(Part::Output)),
        ] {
            known.extend(wanted.then_some(setting));
        }
        known.extend(module.options.iter().map(|(name, _)| name.as_str()));
        let unknown: Vec<_> = section.keys().filter(|key| !known.contains(key)).collect();
        for key in &unknown {
            let text = format!("{driver} has no setting {key}");
            problems.push(section.problem(key, None, text));
        }

        let class = self.class(section, &name, driver, &package);
        let given = class.map_err(|problem| problems.push(problem)).ok();
        let mut options = Vec::new();
        if let Some(bus) = needs.iter().find(|b| b.part == Part::I2c) {
            match i2c_address(section, driver, &bus.addresses) {
                Ok(address) => options.push((ADDRESS.to_owned(), address)),
                Err(problem) => problems.push(problem),
            }
        }
        let mut sizes = Vec::new();
        for (key, choice) in &module.options {
            match option(section, driver, &crate_name, key, choice) {
                Ok(Value::Size(size)) => sizes.push(size),
                Ok(Value::Field(value)) => options.push((key.clone(), value)),
                Err(problem) => problems.push(problem),
            }
        }
        if !unknown.is_empty() {
            let options = module.options.iter();
            let lines: Vec<_> = options
                .map(|(key, o)| format!("\n    {key} = {o}"))
                .collect();
            let text = match lines[..] {
                [] => format!("{driver} has no options"),
                _ => format!("the options of {driver} are:{}", lines.concat()),
            };
            problems.push(section.problem("driver", None, text));
        }

        // Last, because it takes pins and places that other devices could have.
        let mut wires = Vec::new();
        let mut pins = Vec::new();
        let mut places = Vec::new();
        let names: Vec<_> = needs.iter().map(|b| b.name.as_str()).collect();
        match bindings(section, &names, &[], driver) {
            Err(problem) => problems.push(problem),
            Ok(bind) => {
                for binding in needs {
                    let key = &binding.name;
                    match self.wire(
                        section,
                        &bind,
                        key,
                        binding.part,
                        &name,
                        driver,
                        buses,
                        later,
                    ) {
                        Ok((kind, value, pin)) => {
                            places.push(match pin {
                                Some(pin) => format!("GPIO{pin}"),
                                None => value.clone(),
                            });
                            pins.extend(pin.map(|pin| (key.clone(), pin)));
                            wires.push(Wire {
                                name: key.clone(),
                                kind,
                                value,
                            });
                        }
                        // Pins can share a setting that is wrong.
                        Err(problem) if problems.contains(&problem) => {}
                        Err(problem) => problems.push(problem),
                    }
                }
            }
        }
        if let Some(bus) = wires.iter().find(|w| w.kind == I2C_BUS) {
            let place = address(section, &bus.value, &name, later);
            problems.extend(place.err());
        }
        let class = super::class_of(section).map_err(|problem| vec![problem])?;
        match given {
            Some(given) if problems.is_empty() => Ok(Device {
                name,
                line: section.line,
                driver: driver.to_owned(),
                class,
                kind: "",
                place: places.join(", "),
                pins,
                fields: Vec::new(),
                outside: Some(Outside {
                    crate_name,
                    device: module.device.clone(),
                    wires,
                    sizes,
                    options,
                    given,
                }),
                keeps_in_sleep: false,
            }),
            _ => Err(problems),
        }
    }

    /// The type in `auris::wiring` for one binding, the code that makes it, and its pin.
    #[allow(clippy::too_many_arguments)]
    fn wire(
        &mut self,
        section: &Section,
        bind: &Section,
        key: &str,
        part: Part,
        name: &str,
        driver: &str,
        buses: &[Section],
        later: &mut Later,
    ) -> Result<(&'static str, String, Option<u8>), Problem> {
        let how = match part {
            Part::Input => Use::Input,
            Part::Output | Part::Pwm | Part::Bits => Use::Output,
            Part::I2c => {
                let bus = bus_name(bind, key, driver, I2C, buses)?;
                return Ok((I2C_BUS, bus, None));
            }
            Part::Analog | Part::Uart | Part::OneWire => {
                unreachable!("version 2 of the driver interface has no such binding")
            }
        };
        let active_low = section.has(ACTIVE_LOW) && section.flag(ACTIVE_LOW)?;
        // Before the pin is taken, so that a wrong frequency is not two problems.
        let hz = match part {
            Part::Pwm => Some(section.number(FREQUENCY, PWM_HZ)?),
            _ => None,
        };
        let pin = self.pin(bind, key, name, how)?;
        let at = code(pin);
        let (kind, value) = if let Some(hz) = hz {
            let (output, timer) = self.pwm(section, name, hz, later)?;
            let value = format!(
                "::auris::wiring::PwmOutput::new({at}, {output}, {timer}, {hz}, {active_low})"
            );
            ("PwmOutput", value)
        } else if part == Part::Bits {
            let most = self.target.shared.bit_outputs;
            if later.bit_outputs == most {
                let text = format!(
                    "{name} needs an output for bits, but the chip has only {most}, and another device has it. Leave one out"
                );
                return Err(section.problem("", Some("HW-010"), text));
            }
            later.bit_outputs += 1;
            (BITS, format!("::auris::wiring::BitPulses::new({at})"))
        } else if part == Part::Input {
            let pull = self.pull(section, pin)?;
            self.glitch(bind, key, name, later);
            (
                "Input",
                format!("::auris::wiring::Input::new({at}, {pull})"),
            )
        } else {
            let value = format!("::auris::wiring::Output::new({at}, {active_low})");
            match active_low {
                true => (
                    "__LowOutput",
                    format!("::auris::wiring::__LowOutput({value})"),
                ),
                false => ("Output", value),
            }
        };
        Ok((kind, value, Some(pin)))
    }

    fn class(
        &self,
        section: &Section,
        name: &str,
        driver: &str,
        package: &Package,
    ) -> Result<Given, Problem> {
        let provides: Vec<_> = package.provides.iter().map(|i| i.to_string()).collect();
        self.given(section, name, driver, &provides)
    }

    /// What a program gets of this device, if the driver has the class that the board file asks for.
    pub(super) fn given(
        &self,
        section: &Section,
        name: &str,
        driver: &str,
        provides: &[String],
    ) -> Result<Given, Problem> {
        let class = match section.has(CLASS) {
            true => Some(section.text(CLASS)?),
            false => None,
        };
        let given = self.sources.classes.give(provides, class);
        given.map_err(|missing| {
            let all = match provides {
                [] => "nothing that has a class yet".to_owned(),
                _ => format!("only: {}", provides.join(", ")),
            };
            let text = match (missing, class) {
                (Missing::Class, Some(class)) => {
                    format!("{name} has to be {class}, but {driver} provides {all}")
                }
                (_, Some(class)) if provides.iter().any(|p| p == class) => {
                    format!("this version of Auris does not know {class}. Update Auris")
                }
                _ => format!(
                    "this version of Auris knows nothing of what {driver} provides: {}. Update Auris",
                    provides.join(", ")
                ),
            };
            section.problem("driver", None, text)
        })
    }
}

/// The type for a bus.
pub const I2C_BUS: &str = "I2cBus";
/// The type for an output for bits.
pub const BITS: &str = "BitPulses";

fn i2c_address(section: &Section, driver: &str, addresses: &[u32]) -> Result<String, Problem> {
    let hex = |n: &u32| format!("0x{n:02x}");
    let known = list(addresses, hex);
    let Some(address) = section.integer(ADDRESS) else {
        let what = match section.has(ADDRESS) {
            true => "has to be a number",
            false => "is missing",
        };
        let place = short_name(section);
        let text = format!("{ADDRESS} of {place} {what}. {driver} can have: {known}");
        return Err(section.problem(ADDRESS, None, text));
    };
    match u32::try_from(address)
        .ok()
        .filter(|n| addresses.contains(n))
    {
        Some(address) => Ok(hex(&address)),
        None => {
            let text = format!("{driver} cannot have the address {address:#04x}, only: {known}");
            Err(section.problem(ADDRESS, Some("HW-008"), text))
        }
    }
}

enum Value {
    Size(u32),
    /// As Rust code.
    Field(String),
}

/// The value of an option, from the board file or its default.
fn option(
    section: &Section,
    driver: &str,
    crate_name: &str,
    key: &str,
    choice: &Choice,
) -> Result<Value, Problem> {
    let there = section.has(key);
    let number = |default: &Option<u32>, fits: &dyn Fn(u32) -> bool| {
        let written = section.integer(key).and_then(|n| u32::try_from(n).ok());
        match there {
            true => written.filter(|&n| fits(n)),
            false => *default,
        }
    };
    let value = match choice {
        Choice::Flag { default } => match there {
            true => section.flag(key).ok(),
            false => Some(*default),
        }
        .map(|on| Value::Field(on.to_string())),
        Choice::OneOf { values, default } => {
            let word = match there {
                true => section.word(key).filter(|w| values.iter().any(|v| v == w)),
                false => default.as_deref(),
            };
            word.map(|word| {
                Value::Field(format!("::{crate_name}::{}::{}", camel(key), camel(word)))
            })
        }
        Choice::Number { min, max, default } => {
            number(default, &|n| (*min..=*max).contains(&n)).map(|n| Value::Field(n.to_string()))
        }
        Choice::OneNumberOf { values, default } => {
            number(default, &|n| values.contains(&n)).map(|n| Value::Field(n.to_string()))
        }
        Choice::Size { min, max, default } => {
            number(default, &|n| (*min..=*max).contains(&n)).map(Value::Size)
        }
    };
    value.ok_or_else(|| {
        let what = if there {
            "has to be"
        } else {
            "is missing. It has to be"
        };
        let text = format!("{key} of {driver} {what}: {choice}");
        section.problem(key, None, text)
    })
}
