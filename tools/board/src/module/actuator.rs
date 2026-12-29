//! Constructs only the controllers selected on this board. The generated helper
//! reexports them under unambiguous Rust names. Nothing from metadata is Rust code.

use crate::{Actuator, Device};
use std::fmt::Write;

const W: &str = "::auris::wiring";
const CORE: &str = "::auris_drivers::actuator_core";

#[derive(Default)]
pub(super) struct Actuators {
    channels: String,
    init: String,
    poll: String,
    manual: String,
    devices: usize,
}

impl Actuators {
    pub(super) fn add(
        &mut self,
        device: &Device,
        actuator: &Actuator,
        background: bool,
        fields: &mut String,
        values: &mut String,
    ) {
        self.devices += 1;
        let name = &device.name;
        let model = actuator.controller.replace('-', "_");
        let get = |key: &str| {
            device
                .fields
                .iter()
                .find(|(role, _)| *role == key)
                .map(|(_, init)| init.as_str())
        };
        let value = |key: &str| get(key).expect("all required bindings were checked");
        let optional =
            |key: &str| get(key).map_or_else(|| "None".to_owned(), |v| format!("Some({v})"));
        let (args, constructor) = match actuator.profile {
            "switched" => (
                vec!["Output"],
                vec![value("output").into(), value("active_low").into()],
            ),
            "pwm" => (vec!["PwmOutput"], vec![value("output").into()]),
            "direction_pwm" => (
                vec!["Output", "PwmOutput"],
                vec![value("direction").into(), value("output").into()],
            ),
            "step_dir" => (
                vec!["Output", "Input"],
                vec![
                    value("step").into(),
                    value("direction").into(),
                    optional("enable"),
                    optional("fault"),
                ],
            ),
            "bridge" => (
                vec!["Output", "PwmOutput", "Input"],
                vec![
                    value("in1").into(),
                    value("in2").into(),
                    value("enable").into(),
                    optional("standby"),
                    optional("fault"),
                ],
            ),
            "dual_pwm" => (
                vec!["PwmOutput", "Input"],
                vec![value("in1").into(), value("in2").into(), optional("fault")],
            ),
            "pulse" => (
                vec!["PwmOutput"],
                vec![value("output").into(), value("frequency_hz").into()],
            ),
            _ => unreachable!("checked profile"),
        };
        let args = args
            .iter()
            .map(|kind| format!("{W}::{kind}"))
            .collect::<Vec<_>>()
            .join(", ");
        let controller = format!("::auris_drivers::controller_{model}::Controller");
        let concrete = format!("{controller}<{args}>");
        let mut construct = format!("{controller}::<{args}>::new({})", constructor.join(", "));
        if let Some(first) = get("ms1") {
            let _ = write!(
                construct,
                ".with_mode_pins([{first}, {}, {}])",
                value("ms2"),
                value("ms3")
            );
        }
        let family = device.kind;
        let module = family.to_ascii_lowercase();
        let sdk = format!("::auris_drivers::{module}::{family}");
        let init = if family == "Pump" {
            let mut calibration = String::new();
            if get("level").is_some() {
                calibration.push_str("require_level: true, ");
            }
            for key in [
                "steps_per_ml",
                "full_flow_ml_min",
                "pulses_per_litre",
                "max_pressure_pa",
                "no_flow_ms",
                "stale_ms",
            ] {
                if let Some(v) = get(key) {
                    let _ = write!(calibration, "{key}: {v}, ");
                }
            }
            format!(
                "{sdk}::with_calibration({construct}, ::auris_drivers::pump::Calibration {{ {calibration}..::core::default::Default::default() }})"
            )
        } else {
            format!("{sdk}::new({construct})")
        };
        let suffix = if background { "Handle" } else { "" };
        let channel = format!("__COMMANDS_{}", name.to_ascii_uppercase());
        let _ = write!(
            fields,
            "\n    /// {} using auris-{}.\n    pub {name}: {sdk}{suffix}<{concrete}>,",
            device.driver, actuator.controller
        );
        let init_board = if background {
            let _ = writeln!(
                self.channels,
                "static {channel}: {CORE}::Channel = {CORE}::Channel::new();"
            );
            let _ = writeln!(self.init, "let mut __device_{name} = {init};");
            format!("{sdk}Handle::new(&{channel})")
        } else {
            init
        };
        let _ = write!(values, "\n            {name}: {init_board},");
        let receiver = if background {
            format!("__device_{name}")
        } else {
            format!("self.{name}")
        };
        let mut feedback = String::new();
        if actuator.feedback {
            let mut sample = String::new();
            for (role, ty, member) in [
                ("flow", "PulseCounter", "pulses"),
                ("encoder", "PulseCounter", "encoder"),
                ("pressure", "VoltageInput", "pressure_pa"),
                ("level", "Input", "low_level"),
            ] {
                let Some(sensor) = get(role) else {
                    continue;
                };
                let field = format!("__{role}_{name}");
                let object = if background {
                    let mutable = if matches!(role, "level" | "pressure") {
                        "mut "
                    } else {
                        ""
                    };
                    let _ = writeln!(self.init, "let {mutable}{field} = {sensor};");
                    field
                } else {
                    let _ = write!(fields, "\n    {field}: {W}::{ty},");
                    let _ = write!(values, "\n            {field}: {sensor},");
                    format!("self.{field}")
                };
                let read = match role {
                    "flow" => format!("{object}.count().ok()?"),
                    "encoder" => format!("i64::try_from({object}.count().ok()?).ok()?"),
                    "level" => format!(
                        "::auris::embedded_hal::digital::InputPin::is_low(&mut {object}).ok()?"
                    ),
                    "pressure" => {
                        let zero = get("pressure_zero_mv").unwrap_or("0");
                        let scale = value("pressure_pa_per_mv");
                        format!(
                            "{object}.measure(cx).ok()?.value.millivolts.checked_sub({zero})?.checked_mul({scale})?"
                        )
                    }
                    _ => unreachable!(),
                };
                let _ = write!(sample, "{member}: Some({read}), ");
            }
            let action = format!(
                "match (|| Some(::auris_drivers::feedback::Sample {{
                    at_us: __now, {sample}..::core::default::Default::default()
                }}))() {{
                    Some(sample) => {receiver}.feedback(sample),
                    None => {receiver}.fail({CORE}::Error::FeedbackLost),
                }}"
            );
            feedback = if background && actuator.pressure {
                // A voltage reading uses 16 ADC conversions. Sample this sensor
                // group at 1 kHz at most, even when another motor needs faster
                // edges. Let the SDK check the age of the actual observation.
                let _ = writeln!(self.init, "let mut __sample_{name} = 0u64;");
                format!(
                    "let __now = cx.now().as_micros();
                     if __now >= __sample_{name} {{
                        let _ = {action};
                        __sample_{name} = __now.saturating_add(1000);
                     }}"
                )
            } else if background {
                format!("let __now = cx.now().as_micros(); let _ = {action};")
            } else {
                format!("let __now = cx.now().as_micros(); {action}?;")
            };
        }
        if background {
            let _ = writeln!(
                self.poll,
                "{feedback}\nlet _ = {receiver}.service(&{channel}, cx.now().as_micros());"
            );
            if actuator.profile == "step_dir" {
                // Earliest due edge wins, up to a 1 ms idle/command poll period.
                let _ = writeln!(
                    self.poll,
                    "let next = {receiver}.next_edge_us().map_or(next, |us| next.min(::auris::Instant::from_micros(us)));"
                );
            }
        } else {
            let _ = writeln!(
                self.manual,
                "
    /// Sample feedback and advance {name}. Call once before a timed command and then regularly.
    pub fn update_{name}(&mut self, cx: &::auris::ThreadCx) -> {CORE}::Result<()> {{
        {feedback}
        {receiver}.update(cx.now().as_micros())
    }}"
            );
        }
    }

    pub(super) fn finish(self) -> String {
        if self.devices == 0 {
            return String::new();
        }
        if !self.manual.is_empty() {
            return format!(
                "\n#[allow(dead_code)]\nimpl Board {{\n{}\n}}\n",
                self.manual
            );
        }
        // The generated thread owns the devices. Only the typed channel handles leave it.
        let stack = 4096 + 512 * self.devices;
        format!(
            "
{}
#[doc(hidden)]
#[::auris::thread(priority = 24, stack = {stack})]
pub(crate) fn __actuators(__cx: ::auris::ThreadCx) -> ! {{
    let cx = &__cx;
    {}
    loop {{
        let next = cx.now() + ::auris::Duration::from_millis(1);
        {}
        if next > cx.now() {{
            cx.sleep_until(next);
        }} else {{
            // A late poll cannot run a burst of make-up steps or starve other threads.
            cx.sleep(::auris::Duration::from_micros(10));
        }}
    }}
}}
",
            self.channels, self.init, self.poll
        )
    }
}
