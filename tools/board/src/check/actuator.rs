//! A board describes signals, never Rust paths or expressions supplied by a package.
//! New models may use a known wiring profile. The build checks the selected crate
//! against the same contract that was used to allocate the board's pins.

use super::{Checker, Device, Later, Use, code, short_name};
use crate::{
    Kind, Package, Part, Problem,
    toml::{File, Section},
};

#[derive(Debug)]
pub struct Actuator {
    /// The registry package is `auris-<controller>`.
    pub controller: String,
    pub version: Option<String>,
    pub profile: &'static str,
    pub bindings: Vec<(&'static str, Part)>,
    pub features: Vec<&'static str>,
    pub feedback: bool,
    pub pressure: bool,
    pub uart: Option<String>,
}

impl Actuator {
    /// The named package must support the very same roles and constructor ABI.
    /// Extra optional bindings are fine, e.g. on a newer release of a controller.
    pub fn check_package(&self, package: &Package) -> Result<(), String> {
        let name = &package.name;
        if *name != format!("auris-{}", self.controller) {
            return Err(format!(
                "expected auris-{} but found {name}",
                self.controller
            ));
        }
        let Kind::Driver { bind, .. } = &package.kind else {
            return Err(format!("{name} is not a driver"));
        };
        let interface = format!("actuator.{}", self.profile);
        if !package
            .provides
            .iter()
            .any(|i| i.name == interface && i.version == 1)
        {
            return Err(format!(
                "{name} must provide {interface}.v1 for this wiring"
            ));
        }
        for (role, expected) in &self.bindings {
            let Some(actual) = bind.iter().find(|b| b.name == *role) else {
                return Err(format!("{name} has no binding {role}"));
            };
            if *expected != actual.part || actual.interrupt {
                return Err(format!(
                    "{name} binding {role} does not accept the board's {expected:?} signal"
                ));
            }
        }
        for required in bind.iter().filter(|b| !b.optional) {
            if !self.bindings.iter().any(|(key, _)| *key == required.name) {
                return Err(format!("{name} requires binding {}", required.name));
            }
        }
        Ok(())
    }
}

// A controller can opt into an existing constructor ABI through its metadata.
// The model names below are shortcuts for omitting `wiring` in a board file.
struct Profile {
    name: &'static str,
    models: &'static [&'static str],
    required: &'static [(&'static str, Part)],
    optional: &'static [(&'static str, Part)],
}

const PROFILES: &[Profile] = &[
    Profile {
        name: "switched",
        models: &["switched", "relay", "solenoid"],
        required: &[("output", Part::Output)],
        optional: &[],
    },
    Profile {
        name: "pwm",
        models: &["pwm-output"],
        required: &[("output", Part::Pwm)],
        optional: &[],
    },
    Profile {
        name: "direction_pwm",
        models: &["direction-pwm"],
        required: &[("direction", Part::Output), ("output", Part::Pwm)],
        optional: &[],
    },
    Profile {
        name: "bridge",
        models: &["l298n", "tb6612fng"],
        required: &[
            ("in1", Part::Output),
            ("in2", Part::Output),
            ("enable", Part::Pwm),
        ],
        optional: &[("standby", Part::Output), ("fault", Part::Input)],
    },
    Profile {
        name: "dual_pwm",
        models: &["drv8833"],
        required: &[("in1", Part::Pwm), ("in2", Part::Pwm)],
        optional: &[("fault", Part::Input)],
    },
    Profile {
        name: "step_dir",
        models: &["step-dir", "a4988", "drv8825", "tmc2209"],
        required: &[("step", Part::Output), ("direction", Part::Output)],
        optional: &[
            ("enable", Part::Output),
            ("fault", Part::Input),
            ("uart", Part::Uart),
            ("ms1", Part::Output),
            ("ms2", Part::Output),
            ("ms3", Part::Output),
        ],
    },
    Profile {
        name: "pulse",
        models: &["esc", "servo"],
        required: &[("output", Part::Pwm)],
        optional: &[],
    },
];

fn profile(section: &Section, model: &str, bind: &Section) -> Result<&'static Profile, Problem> {
    let known = PROFILES.iter().find(|p| p.models.contains(&model));
    if section.has("wiring") {
        let wiring = section.text("wiring")?;
        if let Some(found) = PROFILES.iter().find(|p| p.name == wiring)
            && known.is_none_or(|p| p.name == wiring)
        {
            return Ok(found);
        }
        return Err(section.problem(
            "wiring",
            Some("HW-008"),
            format!("controller {model} does not support wiring {wiring}"),
        ));
    }
    if let Some(known) = known {
        return Ok(known);
    }
    let mut matching = PROFILES.iter().filter(|p| {
        let roles = || p.required.iter().chain(p.optional);
        p.required.iter().all(|(role, _)| bind.has(role))
            && bind
                .keys()
                .all(|role| roles().any(|(key, _)| *key == role) || FEEDBACK.contains(&role))
    });
    if let Some(first) = matching.next()
        && matching.next().is_none()
    {
        return Ok(first);
    }
    let profiles = PROFILES
        .iter()
        .map(|p| p.name)
        .collect::<Vec<_>>()
        .join(", ");
    Err(section.problem(
        "controller",
        Some("HW-008"),
        format!("the pins do not uniquely describe {model}. Set wiring to one of {profiles}"),
    ))
}

const FEEDBACK: &[&str] = &["flow", "pressure", "level", "encoder"];
const MODE: &[&str] = &["ms1", "ms2", "ms3"];

fn device_kind(
    section: &Section,
    pump: bool,
    model: &str,
    profile: &Profile,
) -> Result<(), Problem> {
    if pump && model == "servo" {
        return Err(section.problem(
            "controller",
            Some("HW-008"),
            "a positional servo needs auris-motor".into(),
        ));
    }
    if !section.has("type") {
        return Ok(());
    }
    let kind = section.text("type")?;
    let valid = match (pump, kind) {
        (true, "peristaltic" | "dosing") => true,
        (true, "centrifugal" | "submersible" | "diaphragm" | "gear") => profile.name != "step_dir",
        (true, "solenoid") => profile.name == "switched",
        (false, "dc" | "brushed") => !matches!(profile.name, "step_dir" | "pulse"),
        (false, "stepper") => profile.name == "step_dir",
        (false, "bldc") => profile.name == "pulse" && model != "servo",
        (false, "servo") => profile.name == "pulse" && model != "esc",
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(section.problem(
            "type",
            Some("HW-008"),
            format!("type {kind} is unknown or incompatible with {model}"),
        ))
    }
}

fn mode_bits(section: &Section, model: &str, bind: &Section) -> Result<u32, Problem> {
    let pins = MODE.iter().filter(|key| bind.has(key)).count();
    if pins == 0 && !section.has("microsteps") {
        return Ok(0);
    }
    if pins != 3 || !matches!(model, "a4988" | "drv8825") {
        return Err(section.problem(
            "bind",
            Some("HW-007"),
            "microsteps needs all three mode pins ms1, ms2 and ms3 on an a4988 or drv8825".into(),
        ));
    }
    let steps = section.number("microsteps", 1..=32)?;
    if !steps.is_power_of_two() || (steps == 32 && model == "a4988") {
        return Err(section.problem(
            "microsteps",
            Some("HW-008"),
            format!("{model} does not support {steps} microsteps"),
        ));
    }
    Ok(if model == "a4988" && steps == 16 {
        7
    } else {
        steps.ilog2()
    })
}

fn version(section: &Section) -> Result<Option<String>, Problem> {
    if !section.has("controller_version") {
        return Ok(None);
    }
    let version = section.text("controller_version")?;
    let (release, suffix) = version.split_once('-').unwrap_or((version, ""));
    let number = |n: &str| n.parse::<u64>().is_ok_and(|v| v.to_string() == n);
    if release.split('.').count() != 3
        || !release.split('.').all(number)
        || version.contains('-')
            && !suffix.split('.').all(|s| {
                !s.is_empty()
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && (s.bytes().any(|b| !b.is_ascii_digit()) || number(s))
            })
    {
        return Err(section.problem(
            "controller_version",
            None,
            "controller_version must be an exact release such as 0.1.0-preview.1".into(),
        ));
    }
    Ok(Some(version.into()))
}

impl Checker<'_> {
    pub(super) fn actuator(
        &mut self,
        section: &Section,
        buses: &[Section],
        later: &mut Later,
    ) -> Result<Device, Problem> {
        section.only(&[
            "driver",
            "controller",
            "controller_version",
            "type",
            "bind",
            "wiring",
            "active_low",
            "frequency_hz",
            "microsteps",
            "calibration",
        ])?;
        let name = short_name(section);
        let pump = section.word("driver") == Some("auris-pump");
        let model = section.text("controller")?;
        if model.len() > 58
            || !model.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
        {
            return Err(section.problem(
                "controller",
                None,
                "use the controller name without auris-, in small letters, digits and hyphens"
                    .into(),
            ));
        }
        let bind = section.table("bind")?;
        let profile = profile(section, model, &bind)?;
        device_kind(section, pump, model, profile)?;
        let active_low = section.has("active_low") && section.flag("active_low")?;
        if section.has("active_low")
            && !matches!(profile.name, "switched" | "pwm" | "direction_pwm")
        {
            return Err(section.problem(
                "active_low",
                None,
                "this controller fixes its signal polarities".into(),
            ));
        }
        let required = profile.required;
        let optional = profile.optional;
        let mut known = required
            .iter()
            .chain(optional)
            .map(|(key, _)| *key)
            .collect::<Vec<_>>();
        if pump {
            known.extend(["flow", "pressure", "level"]);
        } else {
            known.push("encoder");
        }
        bind.only(&known)?;
        for &(role, _) in required {
            if !bind.has(role) {
                return Err(bind.problem(
                    role,
                    Some("HW-007"),
                    format!("{model} needs binding {role}"),
                ));
            }
        }
        if bind.has("uart") && profile.models.contains(&model) && model != "tmc2209" {
            return Err(bind.problem(
                "uart",
                Some("HW-007"),
                format!("{model} does not support a UART"),
            ));
        }
        let bits = mode_bits(section, model, &bind)?;
        let pulse = profile.name == "pulse";
        let hz = if section.has("frequency_hz") {
            if !required.iter().any(|(_, part)| *part == Part::Pwm) {
                return Err(section.problem(
                    "frequency_hz",
                    None,
                    format!("{model} has no PWM binding"),
                ));
            }
            section.number("frequency_hz", if pulse { 10..=400 } else { 10..=40_000 })?
        } else if pulse {
            50
        } else {
            20_000
        };

        let mut pins = Vec::new();
        let mut fields = Vec::new();
        let mut bindings = Vec::new();
        let mut uart = None;
        for &(role, part) in required.iter().chain(optional) {
            if !bind.has(role) {
                continue;
            }
            bindings.push((role, part));
            if part == Part::Uart {
                let bus = bind.text(role)?;
                let duplex = buses
                    .iter()
                    .find(|b| short_name(b) == bus && b.word("type") == Some("uart"));
                if !duplex.is_some_and(|b| {
                    b.table("bind")
                        .is_ok_and(|pins| pins.has("tx") && pins.has("rx"))
                        && b.word("parity").is_none_or(|parity| parity == "none")
                        && b.integer("stop_bits").is_none_or(|stops| stops == 1)
                }) {
                    return Err(bind.problem(
                        role,
                        Some("HW-007"),
                        "use a UART with tx and rx, 8 bits, no parity and one stop bit".into(),
                    ));
                }
                if later.actuator_uarts.iter().any(|taken| taken == bus) {
                    return Err(bind.problem(
                        role,
                        Some("HW-003"),
                        format!("{bus} already belongs to a controller"),
                    ));
                }
                later.actuator_uarts.push(bus.to_owned());
                uart = Some(bus.to_owned());
                continue;
            }
            let how = if part == Part::Input {
                Use::Input
            } else {
                Use::Output
            };
            let pin = self.pin(&bind, role, &name, how)?;
            pins.push((role, pin));
            let source = code(pin);
            let init = match part {
                Part::Output => {
                    let high = (role == "output" && active_low)
                        || role == "enable"
                        || MODE
                            .iter()
                            .position(|key| *key == role)
                            .is_some_and(|n| bits & (1 << n) != 0);
                    format!("::auris::wiring::Output::new({source}, {high})")
                }
                Part::Pwm => {
                    let (output, timer) = self.pwm(section, &name, hz, later)?;
                    format!(
                        "::auris::wiring::PwmOutput::new({source}, {output}, {timer}, {hz}, {active_low})"
                    )
                }
                Part::Input => {
                    self.glitch(&bind, role, &name, later);
                    format!("::auris::wiring::Input::new({source}, ::auris::wiring::Pull::None)")
                }
                _ => unreachable!("only controller roles from PROFILES"),
            };
            fields.push((role, init));
        }
        fields.push(("active_low", active_low.to_string()));
        fields.push(("frequency_hz", hz.to_string()));
        let feedback = FEEDBACK.iter().any(|key| bind.has(key));
        let pressure = bind.has("pressure");
        for &role in FEEDBACK.iter().filter(|role| bind.has(role)) {
            let how = if role == "pressure" {
                Use::Analog
            } else {
                Use::Input
            };
            let pin = self.pin(&bind, role, &name, how)?;
            pins.push((role, pin));
            let source = code(pin);
            let init = match role {
                "flow" | "encoder" => {
                    self.glitch(&bind, role, &name, later);
                    let unit = later.counters;
                    if unit >= 8 || self.target.chip != "esp32" {
                        return Err(bind.problem(
                            role,
                            Some("HW-010"),
                            "no free pulse counter for this sensor".into(),
                        ));
                    }
                    later.counters += 1;
                    format!("::auris::wiring::PulseCounter::new({source}, {unit})")
                }
                "level" => {
                    self.glitch(&bind, role, &name, later);
                    format!("::auris::wiring::Input::new({source}, ::auris::wiring::Pull::None)")
                }
                _ => {
                    later.adc = true;
                    format!(
                        "::auris::wiring::VoltageInput::new(::auris::wiring::AnalogPin::new({source}), 0, 0, None)"
                    )
                }
            };
            fields.push((role, init));
        }

        if section.has("calibration") {
            if !pump {
                return Err(section.problem(
                    "calibration",
                    None,
                    "calibration belongs to a pump".into(),
                ));
            }
            if let Some(path) = section.word("calibration") {
                let file = File::open(path, self.open)?;
                pump_calibration(&file.root(), true, profile, &bind, &mut fields)?;
            } else {
                pump_calibration(
                    &section.table("calibration")?,
                    false,
                    profile,
                    &bind,
                    &mut fields,
                )?;
            }
        } else if bind.has("flow") || pressure {
            return Err(section.problem(
                "bind",
                None,
                "flow and pressure readings require pump calibration".into(),
            ));
        }
        let actuator = Actuator {
            controller: model.into(),
            version: version(section)?,
            profile: profile.name,
            bindings,
            uart,
            feedback,
            pressure,
            features: if feedback {
                vec!["feedback"]
            } else {
                Vec::new()
            },
        };
        Ok(Device {
            actuator: Some(actuator),
            name,
            line: section.line,
            driver: if pump { "auris-pump" } else { "auris-motor" },
            kind: if pump { "Pump" } else { "Motor" },
            place: format!("GPIO{}", pins[0].1),
            pins,
            fields,
        })
    }
}

fn pump_calibration(
    cal: &Section,
    file: bool,
    profile: &Profile,
    bind: &Section,
    fields: &mut Vec<(&'static str, String)>,
) -> Result<(), Problem> {
    let mut keys = vec!["full_flow_ml_min"];
    if FEEDBACK.iter().any(|role| bind.has(role)) {
        keys.push("stale_ms");
    }
    if profile.name == "step_dir" {
        keys.push("steps_per_ml");
    }
    if bind.has("flow") {
        keys.extend(["pulses_per_litre", "no_flow_ms"]);
    }
    if bind.has("pressure") {
        keys.extend(["pressure_zero_mv", "pressure_pa_per_mv", "max_pressure_pa"]);
    }
    if file {
        keys.push("schema");
    }
    cal.only(&keys)?;
    for key in keys.into_iter().filter(|k| *k != "schema") {
        let required = matches!(
            key,
            "pulses_per_litre" | "pressure_pa_per_mv" | "max_pressure_pa"
        );
        if required || cal.has(key) {
            let range = if key == "pressure_zero_mv" {
                0..=2200
            } else {
                1..=u32::MAX
            };
            fields.push((key, cal.number(key, range)?.to_string()));
        }
    }
    Ok(())
}
