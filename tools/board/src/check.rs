//! The checks of a board file against its target. The codes are those of the product plan.

use std::cell::OnceCell;

use crate::{
    Dependency, Problem, Sources,
    clock::Clock,
    drivers::{
        ACTIVE_LOW, ADDRESS, Bind, CALIBRATION, DRIVERS, Driver, EDGE, FREQUENCY, I2C, IN_SLEEP,
        LOWER, ONE_WIRE, PULL, SPI, Setting, UART, UPPER,
    },
    power::Power,
    sleep::Sleep,
    target::Target,
    toml::{File, Section},
};

mod outside;

pub use outside::Outside;
pub(crate) use outside::{BITS, I2C_BUS};

/// The wiring, with everything checked.
#[derive(Debug)]
pub struct Board {
    pub buses: Vec<Bus>,
    pub devices: Vec<Device>,
    /// `None` if the service is off.
    pub clock: Option<Clock>,
    /// `None` if the service is off.
    pub power: Option<Power>,
    /// `None` if the service is off.
    pub sleep: Option<Sleep>,
}

#[derive(Debug)]
pub struct Bus {
    pub name: String,
    pub line: Option<usize>,
    /// Such as i2c.
    pub kind: &'static str,
    /// What `bind` calls each pin, such as sda, and its number. In the order of the driver.
    pub pins: Vec<(&'static str, u8)>,
    /// With its unit. `None` if the bus has only one, or if each device has its own.
    pub speed: Option<(u32, &'static str)>,
    /// Name and value, as Rust code, of what the function in `auris::wiring` takes after its number.
    pub fields: Vec<(&'static str, String)>,
}

#[derive(Debug)]
pub struct Device {
    pub name: String,
    pub line: Option<usize>,
    pub driver: String,
    /// If the board file says it.
    pub class: Option<String>,
    /// Its type in `auris::wiring`. Empty if its driver is a package of the project.
    pub kind: &'static str,
    /// Where it is connected, such as GPIO23 or i2c0.
    pub place: String,
    /// What `bind` calls each pin, such as output, and its number.
    pub pins: Vec<(String, u8)>,
    /// Name and value, as Rust code. Its type takes the values in this order.
    pub fields: Vec<(&'static str, String)>,
    /// If its driver is a package of the project.
    pub outside: Option<Outside>,
    /// An output that does not go off in deep sleep.
    pub keeps_in_sleep: bool,
}

impl Device {
    /// The pin that it is connected to, if it is not on a bus.
    pub fn pin(&self) -> Option<u8> {
        self.place.strip_prefix("GPIO")?.parse().ok()
    }

    /// What `bind` calls that place, such as input.
    pub fn binding(&self) -> &'static str {
        self.fields.first().map_or("", |(name, _)| name)
    }
}

/// What a pin has to be able to do.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Input,
    Output,
    Analog,
    /// Driven by both sides, so it has to be able to drive.
    BusLine,
}

/// Of a bus: the resistors from each line to 3.3 V, all together.
const PULL_UPS: &str = "pull_up_ohms";
/// I2C devices only have to pull 3 mA, and then the line may still be at 0.4 V.
const LOWEST_PULL_UP: u32 = 1000;

/// The I2C standard lets a line take 1000 ns to rise up to 100 kHz, and 300 ns above that. This
/// takes 0.85 times the resistance and the capacitance. Both lines have 50 pF here, a bus with
/// short wires and few devices. Longer wires need lower resistors, which nothing checks.
fn highest_pull_up(frequency_hz: u32) -> u32 {
    if frequency_hz <= 100_000 {
        23_500
    } else {
        7_000
    }
}

/// Datasheets of 1-Wire devices, such as that of the DS18B20, ask for about 5 kOhm. They sink 4 mA
/// at 0.4 V, so `LOWEST_PULL_UP` fits them too.
const HIGHEST_ONE_WIRE_PULL_UP: u32 = 5100;

struct Claim {
    pin: u8,
    by: String,
    line: Option<usize>,
}

struct Checker<'a> {
    target: &'a Target,
    claims: Vec<Claim>,
    /// Every number in the file that could be a pin, so that no advice names one of them.
    mentioned: Vec<i64>,
    /// Whether a release has a shell that asks for signatures. It takes random numbers from the ADC.
    signed_shell: bool,
    warnings: &'a mut Vec<Problem>,
    sources: &'a Sources<'a>,
    /// Asked for at the first driver that is not one of Auris.
    dependencies: OnceCell<Result<Vec<Dependency>, String>>,
}

/// Reports one problem at most for each bus, and for each device with a driver of Auris. `None` if the file cannot be used.
pub fn board(
    file: &File,
    sources: &Sources,
    target: &Target,
    signed_shell: bool,
    problems: &mut Vec<Problem>,
    warnings: &mut Vec<Problem>,
) -> Option<Board> {
    let mut keep = |problem| problems.push(problem);
    let root = file.root();
    let sections = |key: &str| -> Result<Vec<Section>, Problem> {
        if !root.has(key) {
            return Ok(Vec::new());
        }
        let all = root.table(key)?;
        all.keys().map(|name| all.table(name)).collect()
    };
    let read = about(&root).and_then(|()| Ok((sections("buses")?, sections("devices")?)));
    let (bus_sections, device_sections) = read.map_err(&mut keep).ok()?;

    let mentioned = bus_sections
        .iter()
        .chain(&device_sections)
        .filter_map(|section| section.table("bind").ok())
        .flat_map(|bind| {
            bind.keys()
                .filter_map(|k| bind.integer(k))
                .collect::<Vec<_>>()
        })
        .collect();
    let console = target.pins.console.iter().map(|&pin| Claim {
        pin,
        by: "the serial console".into(),
        line: None,
    });
    let mut checker = Checker {
        target,
        claims: console.collect(),
        mentioned,
        signed_shell,
        warnings,
        sources,
        dependencies: OnceCell::new(),
    };

    let mut later = Later::default();
    let mut buses = Vec::new();
    for section in &bus_sections {
        match checker.bus(section, &mut later) {
            Ok(bus) => buses.push(bus),
            Err(problem) => keep(problem),
        }
    }
    let mut devices = Vec::new();
    for section in &device_sections {
        match checker.device(section, &bus_sections, &mut later) {
            Ok(device) => devices.push(device),
            Err(all) => all.into_iter().for_each(&mut keep),
        }
    }
    if later.adc || signed_shell {
        checker.warnings.append(&mut later.glitches);
    }
    Some(Board {
        buses,
        devices,
        clock: None,
        power: None,
        sleep: None,
    })
}

/// What only several devices together can break.
#[derive(Default)]
struct Later {
    /// Name of the bus, address, name of the device, line.
    addresses: Vec<(String, u32, String, Option<usize>)>,
    /// Group, pin, name of the device.
    edges: Vec<([u8; 2], u8, String)>,
    adc: bool,
    /// The frequency of each PWM output, and each different one.
    pwm: Vec<u32>,
    pwm_frequencies: Vec<u32>,
    pulse_inputs: usize,
    bit_outputs: usize,
    /// Warnings that count only if something uses the ADC.
    glitches: Vec<Problem>,
}

/// Checks `[board]`. The target was read before.
fn about(root: &Section) -> Result<(), Problem> {
    let board = root.table("board")?;
    board.only(&["name", "revision", "target", "test_only", "usb_serial"])?;
    board.text("name")?;
    for key in ["revision", "usb_serial"] {
        if board.has(key) {
            board.text(key)?;
        }
    }
    if board.has("test_only") {
        board.flag("test_only")?;
    }
    Ok(())
}

impl Checker<'_> {
    fn bus(&mut self, section: &Section, later: &mut Later) -> Result<Bus, Problem> {
        section.only(match section.word("type") {
            Some(UART) => &["type", "bind", "baud", "parity", "stop_bits"],
            Some(SPI) => &["type", "bind"],
            Some(ONE_WIRE) => &["type", "bind", PULL_UPS],
            _ => &["type", "bind", FREQUENCY, PULL_UPS],
        })?;
        let name = short_name(section);
        let kind = section.text("type")?;
        let buses = &self.target.buses;
        let Some(port) = buses.iter().find(|p| p.name == name && p.kind == kind) else {
            let known: Vec<_> = buses
                .iter()
                .map(|p| format!("{} (type {})", p.name, p.kind))
                .collect();
            let text = format!(
                "{} has no bus {name} of the type {kind}. It has: {}",
                self.target.id,
                known.join(", ")
            );
            return Err(section.problem("type", Some("HW-008"), text));
        };
        let owner = format!("the bus {name}");
        let speed = |key| match &port.frequency_hz {
            Some(range) => section.number(key, range.clone()),
            None => Err(section.problem("type", None, format!("{name} has no speed"))),
        };
        let mut bus = Bus {
            name: name.clone(),
            line: section.line,
            kind: I2C,
            pins: Vec::new(),
            speed: None,
            fields: Vec::new(),
        };
        match kind {
            I2C => {
                bus.speed = Some((speed(FREQUENCY)?, "Hz"));
                let bind = bindings(section, &["sda", "scl"], &[], &owner)?;
                self.lines(
                    &bind,
                    &mut bus,
                    &[("sda", Use::BusLine), ("scl", Use::BusLine)],
                )?;
                self.pull_ups(section, &bus)?;
            }
            ONE_WIRE => {
                bus.kind = ONE_WIRE;
                let bind = bindings(section, &["data"], &[], &owner)?;
                self.lines(&bind, &mut bus, &[("data", Use::BusLine)])?;
                self.pull_ups(section, &bus)?;
            }
            UART => {
                bus.kind = UART;
                let baud = speed("baud")?;
                bus.speed = Some((baud, "baud"));
                let parity = match section.has("parity").then(|| section.word("parity")) {
                    None | Some(Some("none")) => "None",
                    Some(Some("even")) => "Even",
                    Some(Some("odd")) => "Odd",
                    Some(_) => {
                        let text = "parity has to be \"none\", \"even\" or \"odd\"".into();
                        return Err(section.problem("parity", None, text));
                    }
                };
                let stop_bits = match section.has("stop_bits") {
                    true => section.number("stop_bits", 1..=2)?,
                    false => 1,
                };
                let bind = bindings(section, &[], &["tx", "rx"], &owner)?;
                self.lines(&bind, &mut bus, &[("tx", Use::Output), ("rx", Use::Input)])?;
                self.glitch(&bind, "rx", &name, later);
                bus.fields.extend([
                    ("baud", baud.to_string()),
                    ("parity", format!("::auris::wiring::Parity::{parity}")),
                    ("stop_bits", stop_bits.to_string()),
                ]);
            }
            SPI => {
                bus.kind = SPI;
                let bind = bindings(section, &["sck"], &["mosi", "miso"], &owner)?;
                let lines = [
                    ("sck", Use::Output),
                    ("mosi", Use::Output),
                    ("miso", Use::Input),
                ];
                self.lines(&bind, &mut bus, &lines)?;
                self.glitch(&bind, "miso", &name, later);
            }
            _ => {
                let text = format!("Auris knows no bus of the type {kind}");
                return Err(section.problem("type", Some("HW-008"), text));
            }
        }
        Ok(bus)
    }

    /// Checks the pins of a bus. The code gets `Some` or `None` for those that can be missing.
    fn lines(
        &mut self,
        bind: &Section,
        bus: &mut Bus,
        lines: &[(&'static str, Use)],
    ) -> Result<(), Problem> {
        for &(key, how) in lines {
            let needed = matches!(key, "sck") || how == Use::BusLine;
            let value = if needed || bind.has(key) {
                let pin = self.pin(bind, key, &bus.name, how)?;
                bus.pins.push((key, pin));
                let pin = match bus.kind {
                    UART => code(pin),
                    _ => format!("::auris::wiring::__pin({pin})"),
                };
                match needed {
                    true => pin,
                    false => format!("::core::option::Option::Some({pin})"),
                }
            } else {
                "::core::option::Option::None".into()
            };
            bus.fields.push((key, value));
        }
        Ok(())
    }

    /// Warns of an input that the ADC disturbs, if the board turns out to use the ADC or a release has a signed
    /// shell.
    fn glitch(&self, bind: &Section, key: &str, name: &str, later: &mut Later) {
        let pin = bind.integer(key).and_then(|n| u8::try_from(n).ok());
        if let Some(pin) = pin.filter(|pin| self.target.pins.adc_glitch.contains(pin)) {
            let user = if self.signed_shell {
                "the signed shell of a release uses the ADC while the radio is off"
            } else {
                "this board uses the ADC"
            };
            let text = format!(
                "{name} is on GPIO{pin}, which sees a short false pulse when the ADC powers up, and {user}{}",
                self.advice(Use::Input)
            );
            later.glitches.push(bind.problem(key, Some("HW-102"), text));
        }
    }

    /// The resistors that pull the lines of a bus up.
    fn pull_ups(&mut self, section: &Section, bus: &Bus) -> Result<(), Problem> {
        let name = &bus.name;
        let (highest, at, each) = match bus.speed {
            Some((hz, _)) => (
                highest_pull_up(hz),
                format!(" at {hz} Hz"),
                "lines up. Those inside the chip are far too weak. If the devices bring none, put 4700 ohm from each line",
            ),
            None => (
                HIGHEST_ONE_WIRE_PULL_UP,
                String::new(),
                "line up. The one inside the chip is far too weak. If the devices bring none, put 4700 ohm from the line",
            ),
        };
        if !section.has(PULL_UPS) {
            let text = format!(
                "{name} does not say which resistors pull its {each} to 3.3 V, and write {PULL_UPS} = 4700"
            );
            self.warnings
                .push(section.problem(PULL_UPS, Some("HW-103"), text));
            return Ok(());
        }
        let ohms = section.number(PULL_UPS, 1..=1_000_000)?;
        let reason = if ohms < LOWEST_PULL_UP {
            "so low that a device may not be able to pull the line down"
        } else if ohms > highest {
            "so high that the line rises too slowly"
        } else {
            return Ok(());
        };
        let text = format!(
            "{ohms} ohm is {reason} for {name}{at}. Use {LOWEST_PULL_UP} to {highest} ohm, such as 4700. Resistors of several devices on one bus count together, and are lower than each alone"
        );
        Err(section.problem(PULL_UPS, Some("HW-009"), text))
    }

    fn device(
        &mut self,
        section: &Section,
        buses: &[Section],
        later: &mut Later,
    ) -> Result<Device, Vec<Problem>> {
        let one = |problem| vec![problem];
        let name = short_name(section);
        check_name(section, &name, buses).map_err(one)?;
        let driver = section.text("driver").map_err(one)?;
        match DRIVERS.iter().find(|d| d.name == driver) {
            Some(driver) => self
                .own_device(section, name, driver, buses, later)
                .map_err(one),
            // Left out, without a problem.
            None if self.sources.dependencies.is_none() => Err(Vec::new()),
            None => self.outside(section, name, driver, buses, later),
        }
    }

    /// A device with a driver of Auris.
    fn own_device(
        &mut self,
        section: &Section,
        name: String,
        driver: &Driver,
        buses: &[Section],
        later: &mut Later,
    ) -> Result<Device, Problem> {
        self.supports_chip(section, driver)?;
        let mut known = vec!["driver", "class", "bind"];
        known.extend(driver.settings.iter().map(|(name, _)| *name));
        if let [(_, Bind::Input | Bind::Pulse)] = driver.bind {
            known.push(PULL);
        }
        if let [(_, Bind::Output)] = driver.bind {
            known.push(IN_SLEEP);
        }
        section.only(&known)?;
        if section.has("class") {
            let provides: Vec<_> = driver.provides.iter().map(|&p| p.into()).collect();
            self.given(section, &name, driver.name, &provides)?;
        }
        let names: Vec<_> = driver.bind.iter().map(|(name, _)| *name).collect();
        let bind = bindings(section, &names, &[], driver.name)?;

        let mut place = None;
        let mut pins = Vec::new();
        let mut fields = Vec::new();
        for &(key, what) in driver.bind {
            let how = match what {
                Bind::Bus(kind) => {
                    let bus = bus_name(&bind, key, driver.name, kind, buses)?;
                    fields.push((key, bus.clone()));
                    place = Some(bus);
                    continue;
                }
                Bind::Input | Bind::Pulse => Use::Input,
                Bind::Output | Bind::ChipSelect | Bind::Pwm => Use::Output,
                Bind::Analog => Use::Analog,
            };
            let pin = self.pin(&bind, key, &name, how)?;
            pins.push((key.to_owned(), pin));
            place.get_or_insert_with(|| format!("GPIO{pin}"));
            match what {
                Bind::Input => {
                    let pull = self.pull(section, pin)?;
                    self.glitch(&bind, key, &name, later);
                    let code = format!("::auris::wiring::Input::new({}, {pull})", code(pin));
                    fields.push((key, code));
                }
                Bind::Output | Bind::ChipSelect => {
                    let off = what == Bind::ChipSelect
                        || section.has(ACTIVE_LOW) && section.flag(ACTIVE_LOW)?;
                    let code = format!("::auris::wiring::Output::new({}, {off})", code(pin));
                    fields.push((key, code));
                }
                Bind::Analog => {
                    later.adc = true;
                    let code = format!(
                        "const {{ ::auris::wiring::AnalogPin::new(::auris::wiring::__pin({pin})) }}"
                    );
                    fields.push((key, code));
                }
                Bind::Pwm => {
                    // Before it takes one of the few places.
                    let (_, setting) = driver
                        .settings
                        .iter()
                        .find(|(key, _)| *key == FREQUENCY)
                        .expect("a PWM output has a frequency");
                    let Setting::Range { min, max, .. } = *setting else {
                        unreachable!("the frequency of PWM has a range")
                    };
                    let hz = section.number(FREQUENCY, min..=max)?;
                    let (output, timer) = self.pwm(section, &name, hz, later)?;
                    fields.extend([
                        (key, code(pin)),
                        ("number of the output", output.to_string()),
                        ("number of the frequency", timer.to_string()),
                    ]);
                }
                Bind::Pulse => {
                    let pull = self.pull(section, pin)?;
                    self.glitch(&bind, key, &name, later);
                    let number = later.pulse_inputs;
                    let most = self.target.shared.pulse_inputs;
                    if number == most {
                        let text = format!(
                            "{name} would be pulse input {} of this board, but the chip can only measure {most} at once. Leave one out",
                            number + 1
                        );
                        return Err(section.problem("", Some("HW-010"), text));
                    }
                    later.pulse_inputs += 1;
                    fields.extend([
                        (key, code(pin)),
                        (PULL, pull.into()),
                        ("number of the input", number.to_string()),
                    ]);
                }
                Bind::Bus(_) => {}
            }
        }
        let place = place.unwrap_or_default();

        for &(key, setting) in driver.settings {
            let value = match setting {
                Setting::Flag => (section.has(key) && section.flag(key)?).to_string(),
                Setting::Number { default, .. } if !section.has(key) => default.to_string(),
                Setting::Number { max, .. } => section.number(key, 0..=max)?.to_string(),
                Setting::Range {
                    default: Some(default),
                    ..
                } if !section.has(key) => default.to_string(),
                Setting::Range { min, max, .. } => section.number(key, min..=max)?.to_string(),
                Setting::BusFrequency => {
                    let port = self.target.buses.iter().find(|p| p.name == place);
                    let range = port.and_then(|p| p.frequency_hz.clone());
                    let range = range.unwrap_or(1..=u32::MAX);
                    section.number(key, range)?.to_string()
                }
                Setting::Calibration => match section.has(key) {
                    true => self.calibration(section)?,
                    false => "::core::option::Option::None".into(),
                },
                Setting::I2cAddress { only } => {
                    let address = section.number(key, 0x08..=0x77)?;
                    if let Some(only) = only.filter(|&only| only != address) {
                        let text = format!(
                            "{} works only with the address 0x{only:02x}, but {name} has 0x{address:02x}. Write {key} = 0x{only:02x}, and put a second one on another bus",
                            driver.name
                        );
                        return Err(section.problem(key, Some("HW-008"), text));
                    }
                    format!("0x{address:02x}")
                }
            };
            fields.push((key, value));
        }
        let keeps_in_sleep = match section.has(IN_SLEEP) {
            true => match section.text(IN_SLEEP)? {
                "off" => false,
                "keep" => true,
                other => {
                    let text = format!("{IN_SLEEP} is {other}. Use off or keep");
                    return Err(section.problem(IN_SLEEP, None, text));
                }
            },
            false => false,
        };
        resistors(section, &name)?;
        self.edge(section, &bind, names[0], &name, later)?;
        address(section, &place, &name, later)?;
        Ok(Device {
            name,
            line: section.line,
            driver: driver.name.into(),
            class: class_of(section)?,
            kind: driver.kind,
            place,
            pins,
            fields,
            outside: None,
            keeps_in_sleep,
        })
    }

    /// The number of the PWM output and that of the frequency, which outputs with the same one share.
    fn pwm(
        &self,
        section: &Section,
        name: &str,
        hz: u32,
        later: &mut Later,
    ) -> Result<(usize, usize), Problem> {
        let shared = &self.target.shared;
        let output = later.pwm.len();
        if output == shared.pwm_outputs {
            let text = format!(
                "{name} would be PWM output {} of this board, but the chip has only {}. Leave one out",
                output + 1,
                shared.pwm_outputs
            );
            return Err(section.problem("", Some("HW-010"), text));
        }
        let known = later.pwm_frequencies.iter().position(|&other| other == hz);
        let timer = known.unwrap_or(later.pwm_frequencies.len());
        if timer == shared.pwm_frequencies {
            let others: Vec<_> = later.pwm_frequencies.iter().map(u32::to_string).collect();
            let text = format!(
                "{hz} Hz would be PWM frequency {} of this board, but the chip can only make {} different ones. Use one of: {}",
                timer + 1,
                shared.pwm_frequencies,
                others.join(", ")
            );
            return Err(section.problem(FREQUENCY, Some("HW-010"), text));
        }
        if known.is_none() {
            later.pwm_frequencies.push(hz);
        }
        later.pwm.push(hz);
        Ok((output, timer))
    }

    /// The two points of a calibration, as Rust code. They are in a file of their own, because they
    /// belong to one board and not to all boards with the same wiring.
    fn calibration(&self, section: &Section) -> Result<String, Problem> {
        let path = section.text(CALIBRATION)?;
        let file = File::open(path, self.sources.open)?;
        let root = file.root();
        root.only(&["schema", "low", "high"])?;
        let point = |name| {
            let point = root.table(name)?;
            point.only(&["reported_mv", "measured_mv"])?;
            let number = |key| point.number(key, 0..=1_000_000);
            Ok((number("reported_mv")?, number("measured_mv")?))
        };
        let (low, high) = (point("low")?, point("high")?);
        if low.0 >= high.0 || low.1 >= high.1 {
            let text = "both voltages have to be higher in [high] than in [low]. Measure twice, at two voltages that are far apart".into();
            return Err(root.problem("high", None, text));
        }
        Ok(format!("::core::option::Option::Some([{low:?}, {high:?}])"))
    }

    fn supports_chip(&self, section: &Section, driver: &Driver) -> Result<(), Problem> {
        let name = driver.name;
        let chip = &self.target.chip;
        if !driver.chips.contains(&chip.as_str()) {
            let text = format!(
                "the driver {name} does not support the chip {chip}, only: {}",
                driver.chips.join(", ")
            );
            return Err(section.problem("driver", Some("HW-008"), text));
        }
        Ok(())
    }

    /// Checks one pin of a binding, and keeps it for `owner`.
    fn pin(&mut self, bind: &Section, key: &str, owner: &str, how: Use) -> Result<u8, Problem> {
        let pins = &self.target.pins;
        let refuse = |code, text: String| {
            let text = format!("{text}{}", self.advice(how));
            Err(bind.problem(key, Some(code), text))
        };
        let Some(number) = bind.integer(key) else {
            return refuse(
                "HW-007",
                format!("{key} of {owner} has to be a GPIO number"),
            );
        };
        let pin = u8::try_from(number).ok();
        let Some(pin) = pin.filter(|pin| pins.available.contains(pin)) else {
            return refuse("HW-007", format!("{} has no GPIO{number}", self.target.id));
        };
        if pins.flash.contains(&pin) {
            return refuse(
                "HW-002",
                format!("GPIO{pin} belongs to the flash inside the module"),
            );
        }
        if matches!(how, Use::Output | Use::BusLine) && pins.input_only.contains(&pin) {
            return refuse(
                "HW-001",
                format!("{key} of {owner} has to drive GPIO{pin}, which is only an input"),
            );
        }
        if let Some(other) = self.claims.iter().find(|c| c.pin == pin) {
            let line = other.line.map(|n| format!(" in line {n}"));
            return refuse(
                "HW-003",
                format!(
                    "GPIO{pin} is taken by {}{}",
                    other.by,
                    line.unwrap_or_default()
                ),
            );
        }
        if how == Use::Analog {
            // Also without the radio, because no driver supports ADC2.
            if pins.adc2.contains(&pin) {
                return refuse(
                    "HW-005",
                    format!("GPIO{pin} is on ADC2, which Auris leaves to the radio"),
                );
            }
            if !pins.adc1.contains(&pin) {
                return refuse("HW-007", format!("GPIO{pin} is not connected to an ADC"));
            }
        }
        if let Some((_, effect)) = pins.strapping.iter().find(|(p, _)| *p == pin) {
            let text = format!(
                "the chip reads GPIO{pin} when it resets: {effect}. Make sure that {owner} does not pull it the wrong way then{}",
                self.free(how)
                    .map_or(String::new(), |pin| format!(", or use GPIO{pin}"))
            );
            self.warnings.push(bind.problem(key, Some("HW-101"), text));
        }
        self.claims.push(Claim {
            pin,
            by: format!("{key} of {owner}"),
            line: bind.line_of(key),
        });
        Ok(pin)
    }

    /// A pin that would do.
    fn free(&self, how: Use) -> Option<u8> {
        let pins = &self.target.pins;
        let fits = |pin: &&u8| {
            !pins.flash.contains(pin)
                && !pins.console.contains(pin)
                && !pins.adc_glitch.contains(pin)
                && !pins.strapping.iter().any(|(p, _)| p == *pin)
                && !self.mentioned.contains(&i64::from(**pin))
                // Inputs may want a pull.
                && match how {
                    Use::Analog => pins.adc1.contains(pin),
                    _ => !pins.input_only.contains(pin),
                }
        };
        pins.available.iter().find(fits).copied()
    }

    /// The end of a message about a pin.
    fn advice(&self, how: Use) -> String {
        match self.free(how) {
            Some(pin) => format!(", so use another pin, such as GPIO{pin}"),
            None => ", and no other pin that fits is free".into(),
        }
    }

    /// The setting `pull`, as Rust code.
    fn pull(&self, section: &Section, pin: u8) -> Result<&'static str, Problem> {
        if !section.has(PULL) {
            return Ok("::auris::wiring::Pull::None");
        }
        let pull = match section.word(PULL) {
            Some("none") => return Ok("::auris::wiring::Pull::None"),
            Some("up") => "::auris::wiring::Pull::Up",
            Some("down") => "::auris::wiring::Pull::Down",
            _ => {
                let text = "pull has to be \"up\", \"down\" or \"none\"".into();
                return Err(section.problem(PULL, None, text));
            }
        };
        if self.target.pins.input_only.contains(&pin) {
            let text = format!(
                "GPIO{pin} has no pull-up or pull-down. Write `pull = \"none\"` and put a resistor on the board, or use a pin that has them"
            );
            return Err(section.problem(PULL, Some("HW-001"), text));
        }
        Ok(pull)
    }

    /// Only one pin of a group can use edge interrupts.
    fn edge(
        &self,
        section: &Section,
        bind: &Section,
        bind_name: &str,
        name: &str,
        later: &mut Later,
    ) -> Result<(), Problem> {
        if !(section.has(EDGE) && section.flag(EDGE)?) {
            return Ok(());
        }
        let pin = bind.integer(bind_name).and_then(|n| u8::try_from(n).ok());
        let groups = &self.target.pins.edge_groups;
        let group = pin.and_then(|p| groups.iter().find(|g| (g[0]..=g[1]).contains(&p)));
        let (Some(pin), Some(&group)) = (pin, group) else {
            return Ok(());
        };
        if let Some((_, other, by)) = later.edges.iter().find(|e| e.0 == group) {
            let text = format!(
                "edge interrupts of {name} on GPIO{pin} and {by} on GPIO{other} would disturb each other, because only one of GPIO{} to {} can use them. Leave out {EDGE} for one of them, or move one to the other group",
                group[0], group[1]
            );
            return Err(section.problem(EDGE, Some("HW-006"), text));
        }
        later.edges.push((group, pin, name.into()));
        Ok(())
    }
}

/// A divider has both resistors or none.
fn resistors(section: &Section, name: &str) -> Result<(), Problem> {
    let zero = |key| section.integer(key) == Some(0);
    for (key, other) in [(UPPER, LOWER), (LOWER, UPPER)] {
        if section.has(key) && (zero(key) || !section.has(other)) {
            let text = format!(
                "{name} needs both resistors that divide the voltage: {UPPER} from the voltage to the pin, and {LOWER} from the pin to ground. Leave out both if the voltage is on the pin itself"
            );
            return Err(section.problem(key, None, text));
        }
    }
    Ok(())
}

/// `bind`, with all of these names, at least one of `some` if there are any, and no others.
fn bindings<'a>(
    section: &Section<'a>,
    names: &[&str],
    some: &[&str],
    owner: &str,
) -> Result<Section<'a>, Problem> {
    let example = names
        .iter()
        .chain(some)
        .map(|n| format!("{n} = ..."))
        .collect::<Vec<_>>();
    let example = format!("Write `bind = {{ {} }}`", example.join(", "));
    let refuse = |place: &Section, key: &str, text: String| {
        Err(place.problem(key, Some("HW-007"), format!("{text}. {example}")))
    };
    let Ok(bind) = section.table("bind") else {
        return refuse(
            section,
            "bind",
            format!("{} has no bind table", section.name),
        );
    };
    if let Some(name) = names.iter().find(|name| !bind.has(name)) {
        return refuse(
            &bind,
            name,
            format!("{owner} also needs the binding {name}"),
        );
    }
    if !some.is_empty() && !some.iter().any(|name| bind.has(name)) {
        let text = format!("{owner} also needs at least one of: {}", some.join(", "));
        return refuse(&bind, some[0], text);
    }
    let known = |key: &&str| names.contains(key) || some.contains(key);
    if let Some(key) = bind.keys().find(|key| !known(key)) {
        return refuse(&bind, key, format!("{owner} has no binding {key}"));
    }
    Ok(bind)
}

/// The bus that a device is bound to.
fn bus_name(
    bind: &Section,
    key: &str,
    driver: &str,
    kind: &str,
    buses: &[Section],
) -> Result<String, Problem> {
    let fits = |bus: &&Section| bus.word("type") == Some(kind);
    let known: Vec<_> = buses.iter().filter(fits).map(short_name).collect();
    if let Some(name) = bind.word(key)
        && known.iter().any(|k| k == name)
    {
        return Ok(name.into());
    }
    let there = match known[..] {
        [] => {
            let such_as = match kind {
                ONE_WIRE => "onewire0",
                SPI => "spi2",
                UART => "uart1",
                _ => "i2c0",
            };
            format!("There is none yet, so add one, such as [buses.{such_as}]")
        }
        _ => format!("Use one of: {}", known.join(", ")),
    };
    let text = format!("{key} of {driver} has to be the name of a bus of the type {kind}. {there}");
    Err(bind.problem(key, Some("HW-007"), text))
}

/// No two devices on a bus can have the same address.
fn address(section: &Section, bus: &str, name: &str, later: &mut Later) -> Result<(), Problem> {
    let Some(address) = section.integer(ADDRESS).and_then(|n| u32::try_from(n).ok()) else {
        return Ok(());
    };
    let same = |other: &&(String, u32, String, _)| other.0 == bus && other.1 == address;
    if let Some((_, _, other, line)) = later.addresses.iter().find(same) {
        let line = line.map(|n| format!(" in line {n}")).unwrap_or_default();
        let text = format!(
            "{name} has the address 0x{address:02x} on {bus}, and so has {other}{line}. Put one of them on another bus, or give it another address if it can have one"
        );
        return Err(section.problem(ADDRESS, Some("HW-004"), text));
    }
    later
        .addresses
        .push((bus.into(), address, name.into(), section.line));
    Ok(())
}

/// Without `buses.` or `devices.` in front.
fn short_name(section: &Section) -> String {
    let name = section.name.split_once('.').map_or("", |(_, name)| name);
    name.to_owned()
}

/// What the board file says, which has been checked before.
fn class_of(section: &Section) -> Result<Option<String>, Problem> {
    let class = section.has("class").then(|| section.text("class"));
    Ok(class.transpose()?.map(str::to_owned))
}

/// The name becomes a field in Rust, beside the buses.
fn check_name(section: &Section, name: &str, buses: &[Section]) -> Result<(), Problem> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    let refuse = |text: String| Err(section.problem("", None, text));
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(allowed) {
        return refuse(format!(
            "{name:?} cannot be the name of a device. Start with a letter from a to z, and use only a to z, 0 to 9 and _"
        ));
    }
    if crate::KEYWORDS.contains(&name) {
        return refuse(format!(
            "{name} cannot be the name of a device, because it is a word of Rust. Choose another name, such as {name}_1"
        ));
    }
    if name == "gpio" {
        return refuse(
            "gpio cannot be the name of a device, because /dev/gpio is the folder of the pins in the shell. Choose another name, such as gpio_1".into(),
        );
    }
    if buses.iter().any(|bus| short_name(bus) == name) {
        return refuse(format!(
            "{name} is a bus already. Give the device another name"
        ));
    }
    Ok(())
}

/// In a constant, so that a pin that programs cannot use does not compile.
fn code(pin: u8) -> String {
    format!("const {{ ::auris::wiring::__pin({pin}) }}")
}
