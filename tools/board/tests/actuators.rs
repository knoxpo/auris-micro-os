//! Registry controllers are checked against the wiring that board! actually emits.

use auris_board::{Package, Part, Project, Refused, SETTINGS, TARGETS, lines, read_with};
use std::{fs, path::Path};

const HEADER: &str = "schema=1\n[board]\nname='test'\ntarget='esp32-wroom-32'\n";
const APP: &str = "schema=1\n[app]\nprofile='micro'\nboard='test.toml'\n";
const PUMP: &str = "
[devices.water]
driver='auris-pump'
type='peristaltic'
controller='drv8833'
controller_version='0.1.0-preview.1'
bind={ in1=18, in2=19 }
";
const MANUAL: &str = "[services.actuators]\nmode='manual'\nruntime=true\n";
const SMART: &str = "
[buses.uart1]
type='uart'
baud=115200
bind={tx=17,rx=16}
[devices.piston]
driver='auris-motor'
type='stepper'
controller='tmc2209'
bind={step=18,direction=19,enable=21,fault=34,uart='uart1'}
";

fn project(devices: &str, settings: &str) -> Result<Project, Refused> {
    read_with(
        |file| match file {
            SETTINGS => Ok(format!("{APP}{settings}")),
            "test.toml" => Ok(format!("{HEADER}{devices}")),
            "meter.toml" => Ok(
                "schema=1\npulses_per_litre=450\npressure_pa_per_mv=200\nmax_pressure_pa=200000"
                    .into(),
            ),
            _ => Err(format!("missing {file}")),
        },
        TARGETS,
    )
}

fn rejects(devices: &str, why: &str) {
    let errors = lines(&project(devices, "").unwrap_err().problems);
    assert!(errors.contains(why), "expected {why:?} in {errors:?}");
}

#[test]
fn one_controller_two_instances_one_worker() {
    let board = format!(
        "{PUMP}
[devices.fan]
driver='auris-motor'
controller='drv8833'
bind={{in1=21,in2=22}}"
    );
    let project = project(&board, "").unwrap();
    assert!(project.board.background);
    let water = project.board.devices[0].actuator.as_ref().unwrap();
    assert_eq!(water.controller, "drv8833");
    assert_eq!(water.profile, "dual_pwm");
    assert_eq!(water.version.as_deref(), Some("0.1.0-preview.1"));
    assert_eq!(water.features, ["background"]);
    assert_eq!(water.bindings, [("in1", Part::Pwm), ("in2", Part::Pwm)]);
    let source = project.module();
    assert_eq!(source.matches("fn __actuators(").count(), 1);
    for name in [
        "PumpHandle",
        "MotorHandle",
        "__COMMANDS_FAN",
        "__COMMANDS_WATER",
        "__pin(22) }, 3, 0, 20000",
    ] {
        assert!(source.contains(name), "{name} missing from {source}");
    }
    assert!(!source.contains("controller_l298n"));
}

#[test]
fn manual_omits_channels_and_worker_and_tracks_calibration() {
    let board = PUMP.replace(
        "in2=19 }",
        "in2=19, flow=32, level=33, pressure=34 }\ncalibration='meter.toml'",
    );
    let project = project(&board, MANUAL).unwrap();
    assert!(!project.board.background);
    let driver = project.board.devices[0].actuator.as_ref().unwrap();
    assert!(driver.feedback && driver.pressure);
    assert_eq!(driver.features, ["feedback", "runtime"]);
    assert!(project.files.contains(&"meter.toml".into()));
    let source = project.module();
    for name in [
        "::pump::Pump<",
        "fn update_water(",
        "require_level: true",
        "PulseCounter::new",
        "pulses_per_litre: 450",
        "max_pressure_pa: 200000",
        "::InputPin::is_low",
        "Error::FeedbackLost",
    ] {
        assert!(source.contains(name), "{name} missing from {source}");
    }
    for name in ["Channel", "__actuators", "Handle", "::auris::thread"] {
        assert!(!source.contains(name), "{name} leaked into {source}");
    }
    let malformed = board.replace("meter.toml", "missing.toml");
    rejects(&malformed, "missing.toml");
}

#[test]
fn a_dedicated_uart_changes_owners() {
    let code = project(SMART, "").unwrap().module();
    assert!(code.contains("pub piston_uart: ::auris::wiring::Uart,"));
    assert!(!code.contains("pub uart1:"));
    assert!(code.contains("::auris::wiring::__pin(21) }, true)"));
    rejects(&SMART.replace(",rx=16", ""), "use a UART");
    rejects(
        &SMART.replace("tmc2209", "drv8825"),
        "does not support a UART",
    );
    rejects(
        &format!(
            "{SMART}
[devices.second]
driver='auris-motor'
controller='tmc2209'
bind={{step=22,direction=23,uart='uart1'}}"
        ),
        "already belongs",
    );
    rejects(
        &format!(
            "{SMART}
[devices.piston_uart]
driver='auris-gpio-led'
bind={{output=23}}"
        ),
        "reserved for the controller UART",
    );
}

#[test]
fn models_in_the_catalog_match_their_actual_packages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/controllers");
    for (model, roles) in [
        ("switched", "output=18"),
        ("relay", "output=18"),
        ("solenoid", "output=18"),
        ("pwm-output", "output=18"),
        ("direction-pwm", "direction=19,output=18"),
        ("l298n", "in1=18,in2=19,enable=21"),
        ("tb6612fng", "in1=18,in2=19,enable=21,standby=22"),
        ("drv8833", "in1=18,in2=19,fault=35"),
        ("a4988", "step=18,direction=19"),
        ("drv8825", "step=18,direction=19,enable=21"),
        ("step-dir", "step=18,direction=19"),
        ("tmc2209", "step=18,direction=19"),
        ("esc", "output=18"),
        ("servo", "output=18"),
    ] {
        let file = root.join(model).join("Cargo.toml");
        let package = Package::read(
            &file.display().to_string(),
            fs::read_to_string(&file).unwrap(),
        )
        .unwrap();
        let input =
            format!("[devices.x]\ndriver='auris-motor'\ncontroller='{model}'\nbind={{{roles}}}\n");
        let project = project(&input, "").unwrap();
        let driver = project.board.devices[0].actuator.as_ref().unwrap();
        driver.check_package(&package).unwrap();
        assert!(project.module().contains(&format!(
            "controller_{}::Controller",
            model.replace('-', "_")
        )));
    }
}

#[test]
fn new_controller_needs_no_os_registration() {
    let board = PUMP.replace("drv8833", "acme-two");
    let project = project(&board, "").unwrap();
    let driver = project.board.devices[0].actuator.as_ref().unwrap();
    let metadata = "
[package]
name='auris-acme-two'
[package.metadata.auris]
kind='driver'
adi=1
schema=1
stack_bytes=160
heap=false
provides=['actuator.dual_pwm.v1']
bind.in1.type='pwm'
bind.in2.type='pwm'
";
    let check =
        |text: &str| driver.check_package(&Package::read("Cargo.toml", text.to_owned()).unwrap());
    check(metadata).unwrap();
    assert!(check(&metadata.replace(".v1", ".v2")).is_err());
    assert!(check(&metadata.replace("'pwm'", "'gpio-output'")).is_err());
    assert!(check(&format!("{metadata}bind.extra.type='gpio-input'")).is_err());
    assert!(project.module().contains("controller_acme_two::Controller"));
    let ambiguous = board.replace("in1=18, in2=19", "output=18");
    rejects(&ambiguous, "Set wiring");
    assert!(self::project(&format!("{ambiguous}wiring='switched'"), "").is_ok());
}

#[test]
fn bad_settings_and_resource_conflicts_are_rejected() {
    for (from, to, message) in [
        ("in2=19", "in2=18", "HW-003"),
        ("in2=19", "in2=34", "HW-001"),
        ("in2=19", "in2=8", "HW-002"),
        ("in2=19", "in3=19", "unknown setting in3"),
        (", in2=19", "", "needs binding in2"),
        ("drv8833", "bad_name", "small letters"),
        ("peristaltic", "stepper", "incompatible"),
        ("0.1.0-preview.1", "1.*", "exact release"),
        ("in2=19", "in2=19,flow=22", "require pump calibration"),
        ("in2=19", "in2=19,pressure=25", "HW-005"),
        ("in2=19", "in2=19,encoder=25", "unknown setting encoder"),
    ] {
        rejects(&PUMP.replace(from, to), message);
    }
    rejects(&format!("{PUMP}frequency_hz=40001"), "40000");
    let mut board = String::new();
    for (i, pins) in [(4, 13), (14, 16), (17, 18), (19, 21), (22, 23)]
        .iter()
        .enumerate()
    {
        board += &format!(
            "[devices.p{i}]\ndriver='auris-motor'\ncontroller='drv8833'\nbind={{in1={},in2={}}}\n",
            pins.0, pins.1
        );
    }
    rejects(&board, "HW-010");
    let bad_mode = MANUAL.replace("manual", "typo");
    assert!(
        lines(&project(PUMP, &bad_mode).unwrap_err().problems).contains("background or manual")
    );
    assert!(!project("", "").unwrap().board.background);
}

#[test]
fn mode_pins_and_calibration_have_board_specific_limits() {
    let stepper = "
[devices.p]
driver='auris-pump'
controller='a4988'
bind={step=18,direction=19,ms1=21,ms2=22,ms3=23}
microsteps=16
calibration={steps_per_ml=400}
";
    let source = project(stepper, MANUAL).unwrap().module();
    assert!(source.contains(".with_mode_pins(["));
    assert!(source.contains("steps_per_ml: 400"));
    rejects(&stepper.replace("16", "32"), "does not support 32");
    rejects(&stepper.replace(",ms3=23", ""), "all three");
    rejects(&stepper.replace("400", "0"), "steps_per_ml");
    assert!(project(&stepper.replace("a4988", "drv8825").replace("16", "32"), "").is_ok());
}

#[test]
fn pressure_polling_and_step_edges_share_the_background_thread() {
    let board = "
[devices.dispenser]
driver='auris-pump'
controller='step-dir'
bind={step=18,direction=19,pressure=34}
calibration={pressure_pa_per_mv=100,max_pressure_pa=150000}
";
    let source = project(board, "").unwrap().module();
    assert!(source.contains("__device_dispenser.next_edge_us()"));
    assert!(source.contains("__sample_dispenser = __now.saturating_add(1000)"));
    assert!(source.contains("cx.sleep_until(next)"));
    assert!(
        !project(board, MANUAL)
            .unwrap()
            .module()
            .contains("next_edge_us()")
    );
}

#[test]
fn encoder_and_flow_bindings_use_independent_pulse_counters() {
    let mut board = String::new();
    for (i, (output, flow, relay, encoder)) in [
        (4, 13, 14, 16),
        (17, 18, 19, 21),
        (22, 23, 25, 26),
        (27, 34, 32, 35),
    ]
    .into_iter()
    .enumerate()
    {
        board += &format!(
            "[devices.p{i}]
driver='auris-pump'
controller='relay'
active_low=true
bind={{output={output},flow={flow}}}
calibration={{pulses_per_litre=450}}
[devices.m{i}]
driver='auris-motor'
controller='relay'
bind={{output={relay},encoder={encoder}}}
"
        );
    }
    let source = project(&board, MANUAL).unwrap().module();
    assert_eq!(source.matches("::PulseCounter::new(").count(), 8);
    assert!(source.contains("__pin(35) }, 7)"));
    assert!(source.contains("__pin(4) }, true)"));
    board +=
        "[devices.fan]\ndriver='auris-motor'\ncontroller='relay'\nbind={output=33,encoder=36}\n";
    rejects(&board, "no free pulse counter");
}
