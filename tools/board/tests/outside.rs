//! Board files that name a driver from a package of the project. Each rule has an example that is refused,
//! with its file, its line and the reason.

#[path = "outside/common.rs"]
mod common;

use auris_board::{Kind, Package, Problem, Sources, read_from};
use common::{BOARD, try_read};

const SENSOR: &str = r#"[package]
name = "acme-lux"
version = "1.0.0"

[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Lux"
chips = ["esp32"]
provides = ["sensor.light.v1", "sensor.light.continuous.v1", "sensor.smell.v1"]
stack_bytes = 0
heap = false

[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x10, 0x23]

[package.metadata.auris.options.gain]
type = "choice"
values = ["eighth", "half-lux"]
default = "eighth"

[package.metadata.auris.options.exposure_ms]
type = "number"
one_of = [25, 50, 100]
default = 100

[package.metadata.auris.options.average]
type = "number"
min = 1
max = 16

[package.metadata.auris.options.inverted]
type = "flag"

[package.metadata.auris.options.keep]
type = "size"
min = 1
max = 64
default = 8
"#;

const RGB: &str = r#"[package]
name = "acme-rgb"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "RgbLed"
provides = ["light.v1", "light.dim.v1", "light.color.v1"]
stack_bytes = 0
heap = false
[package.metadata.auris.bind]
red.type = "pwm"
green.type = "pwm"
blue.type = "pwm"
"#;

const STRIP: &str = r#"[package]
name = "acme-strip"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Strip"
provides = ["light.strip.v1"]
stack_bytes = 0
heap = false
bind.data.type = "gpio-output"
bind.ready.type = "gpio-input"
[package.metadata.auris.options.count]
type = "size"
min = 1
max = 300
"#;

const ROOM: &str = "[devices.room]
class = \"sensor.light.v1\"
driver = \"acme-lux\"
bind = { bus = \"i2c0\" }
address = 0x23
average = 4
";
const LAMP: &str = "[devices.lamp]
driver = \"acme-rgb\"
bind = { red = 25, green = 26, blue = 27 }
frequency_hz = 1000
";
const ROW: &str = "[devices.row]
driver = \"acme-strip\"
bind = { data = 25, ready = 34 }
count = 60
";

const PACKAGES: &[(&str, &str)] = &[
    ("acme_lux", SENSOR),
    ("acme_rgb", RGB),
    ("acme_strip", STRIP),
];

#[track_caller]
fn module(devices: &str) -> String {
    let project = try_read(devices, PACKAGES);
    project.unwrap_or_else(|e| panic!("{e}")).module()
}

/// Everything that is said about these devices.
#[track_caller]
fn refused(devices: &str, packages: &[(&str, &str)]) -> String {
    match try_read(devices, packages) {
        Ok(_) => panic!("accepted:\n{devices}"),
        Err(all) => all,
    }
}

#[test]
fn a_device_gets_its_options_and_the_defaults() {
    let code = module(ROOM);
    for part in [
        "pub room: self::room::Device,",
        "bus: i2c0,",
        "address: 0x23,",
        "gain: ::acme_lux::Gain::Eighth,",
        "exposure_ms: 100,",
        "average: 4,",
        "inverted: false,",
        "::auris::wiring::ThreadClock<'a>>,\n        8,",
        "impl ::auris::device::light_sensor::v1::LightSensor + ::auris::device::light_sensor::v1::ContinuousLight + use<'a>",
    ] {
        assert!(code.contains(part), "{part} is not in\n{code}");
    }
    // A size is only in the type, and what Auris does not know is left out.
    assert!(!code.contains("keep:") && !code.contains("smell"));
    let all = format!("{ROOM}gain = \"half-lux\"\nexposure_ms = 25\ninverted = true\nkeep = 64\n");
    let code = module(&all);
    for part in [
        "gain: ::acme_lux::Gain::HalfLux,",
        "exposure_ms: 25,",
        "inverted: true,",
        "ThreadClock<'a>>,\n        64,",
    ] {
        assert!(code.contains(part), "{part} is not in\n{code}");
    }
}

#[test]
fn pins_and_outputs_are_made_from_the_settings_of_auris() {
    let project = try_read(LAMP, PACKAGES).unwrap();
    let lamp = &project.board.devices[0];
    assert_eq!(lamp.place, "GPIO25, GPIO26, GPIO27");
    assert_eq!(lamp.pins.len(), 3);
    let code = module(&format!("{LAMP}active_low = true\n"));
    // Three outputs with one frequency, off at first.
    for part in [
        "__pin(25) }, 0, 0, 1000, true)",
        "__pin(27) }, 2, 0, 1000, true)",
    ] {
        assert!(code.contains(part), "{part} is not in\n{code}");
    }
    let code = module(&format!("{ROW}active_low = true\n"));
    let low = "data: ::auris::wiring::__LowOutput(::auris::wiring::Output::new(const { ::auris::wiring::__pin(25) }, true)),";
    assert!(code.contains(low), "{code}");
    assert!(
        code.contains(
            "Input::new(const { ::auris::wiring::__pin(34) }, ::auris::wiring::Pull::None)"
        )
    );
    let code = module(ROW);
    assert!(code.contains(
        "data: ::auris::wiring::Output::new(const { ::auris::wiring::__pin(25) }, false),"
    ));
}

#[test]
fn each_wrong_board_file_is_refused() {
    let lux = "the options of acme-lux are:
    gain = eighth, half-lux; eighth if it is missing
    exposure_ms = 25, 50, 100; 100 if it is missing
    average = 1 to 16; it has to be there
    inverted = true, false; false if it is missing
    keep = 1 to 64; 8 if it is missing";
    // What is replaced in a device, and all that is said then.
    for (device, from, to, message) in [
        // The driver.
        (
            ROOM,
            "acme-lux",
            "acme-dark",
            "board.toml:11: HW-008: the project has no driver acme-dark. Add it with `auris add acme-dark`. It has: auris-gpio-button, auris-gpio-led, auris-mock-indicator, auris-vl53l0x, auris-i2c-device, auris-adc-voltage, auris-spi-device, auris-ds18b20, auris-pwm, auris-pulse-input, acme-lux, acme-rgb, acme-strip".to_owned(),
        ),
        // The class.
        (
            ROOM,
            "sensor.light.v1",
            "sensor.distance.v1",
            "board.toml:11: room has to be sensor.distance.v1, but acme-lux provides only: sensor.light.v1, sensor.light.continuous.v1, sensor.smell.v1".into(),
        ),
        (
            ROOM,
            "sensor.light.v1",
            "sensor.smell.v1",
            "board.toml:11: this version of Auris does not know sensor.smell.v1. Update Auris".into(),
        ),
        (
            ROOM,
            "\"sensor.light.v1\"",
            "1",
            "board.toml:10: class in [devices.room] has to be text in quotes".into(),
        ),
        (
            ROW,
            "count",
            "class = \"light.bank.v1\"\ncount",
            "board.toml:10: row has to be light.bank.v1, but acme-strip provides only: light.strip.v1".into(),
        ),
        // The address.
        (
            ROOM,
            "0x23",
            "0x24",
            "board.toml:13: HW-008: acme-lux cannot have the address 0x24, only: 0x10, 0x23".into(),
        ),
        (
            ROOM,
            "address = 0x23\n",
            "",
            "board.toml:9: address of room is missing. acme-lux can have: 0x10, 0x23".into(),
        ),
        (
            ROOM,
            "0x23",
            "\"0x23\"",
            "board.toml:13: address of room has to be a number. acme-lux can have: 0x10, 0x23".into(),
        ),
        // The options.
        (
            ROOM,
            "average",
            "resolution = 1\naverage",
            format!("board.toml:14: acme-lux has no setting resolution\nboard.toml:11: {lux}"),
        ),
        (
            ROOM,
            "average = 4\n",
            "",
            "board.toml:9: average of acme-lux is missing. It has to be: 1 to 16; it has to be there".into(),
        ),
        (
            ROOM,
            "= 4",
            "= 17",
            "board.toml:14: average of acme-lux has to be: 1 to 16".into(),
        ),
        (
            ROOM,
            "= 4",
            "= -1",
            "board.toml:14: average of acme-lux has to be: 1 to 16".into(),
        ),
        (
            ROOM,
            "average",
            "gain = \"quarter\"\naverage",
            "board.toml:14: gain of acme-lux has to be: eighth, half-lux".into(),
        ),
        (
            ROOM,
            "average",
            "gain = 1\naverage",
            "board.toml:14: gain of acme-lux has to be: eighth, half-lux".into(),
        ),
        (
            ROOM,
            "average",
            "exposure_ms = 26\naverage",
            "board.toml:14: exposure_ms of acme-lux has to be: 25, 50, 100".into(),
        ),
        (
            ROOM,
            "average",
            "inverted = 1\naverage",
            "board.toml:14: inverted of acme-lux has to be: true, false".into(),
        ),
        (
            ROOM,
            "average",
            "keep = 65\naverage",
            "board.toml:14: keep of acme-lux has to be: 1 to 64".into(),
        ),
        (
            ROW,
            "count = 60\n",
            "",
            "board.toml:9: count of acme-strip is missing. It has to be: 1 to 300; it has to be there".into(),
        ),
        (
            LAMP,
            "frequency",
            "gamma = 2\nfrequency",
            "board.toml:12: acme-rgb has no setting gamma\nboard.toml:10: acme-rgb has no options".into(),
        ),
        // The connection.
        (
            ROOM,
            "bus =",
            "wire =",
            "board.toml:12: HW-007: acme-lux also needs the binding bus. Write `bind = { bus = ... }`".into(),
        ),
        (
            ROOM,
            "i2c0",
            "i2c1",
            "board.toml:12: HW-007: bus of acme-lux has to be the name of a bus of the type i2c. Use one of: i2c0".into(),
        ),
        (
            LAMP,
            "= 27",
            "= 34",
            "board.toml:11: HW-001: blue of lamp has to drive GPIO34, which is only an input".into(),
        ),
        (
            LAMP,
            "= 27",
            "= 25",
            "board.toml:11: HW-003: GPIO25 is taken by red of lamp in line 11".into(),
        ),
        // One line for three outputs that share it.
        (
            LAMP,
            "1000",
            "9",
            "board.toml:12: frequency_hz in [devices.lamp] has to be a number from 10 to 40000".into(),
        ),
        (
            LAMP,
            "frequency_hz = 1000\n",
            "",
            "board.toml:9: frequency_hz in [devices.lamp] is missing".into(),
        ),
        (
            LAMP,
            "frequency",
            "active_low = 1\nfrequency",
            "board.toml:12: active_low in [devices.lamp] has to be true or false".into(),
        ),
        (
            ROW,
            "count",
            "pull = \"up\"\ncount",
            "board.toml:12: HW-001: GPIO34 has no pull-up or pull-down".into(),
        ),
        // Settings of Auris that this device has no use for.
        (
            LAMP,
            "frequency",
            "address = 1\nfrequency",
            "board.toml:12: acme-rgb has no setting address\n".into(),
        ),
        (
            ROW,
            "count",
            "frequency_hz = 100\ncount",
            "board.toml:12: acme-strip has no setting frequency_hz\n".into(),
        ),
        (
            ROOM,
            "average",
            "active_low = true\naverage",
            "board.toml:14: acme-lux has no setting active_low\n".into(),
        ),
        (
            LAMP,
            "frequency",
            "pull = \"up\"\nfrequency",
            "board.toml:12: acme-rgb has no setting pull\n".into(),
        ),
    ] {
        assert!(device.contains(from), "{from}");
        let found = refused(&device.replacen(from, to, 1), PACKAGES);
        assert!(found.starts_with(&message), "{message}\nis not in\n{found}");
        let count = message.trim_end().matches("board.toml:").count();
        if !message.ends_with('\n') {
            assert_eq!(found.matches("board.toml:").count(), count, "{found}");
        }
    }
}

/// After another driver was put in, a person sees at once what has to change.
#[test]
fn all_mistakes_of_a_device_are_reported_at_once() {
    let old = ROOM.replace("acme-lux", "acme-rgb").replace("0x23", "0x99");
    let expected = "board.toml:13: acme-rgb has no setting address
board.toml:14: acme-rgb has no setting average
board.toml:11: room has to be sensor.light.v1, but acme-rgb provides only: light.v1, light.dim.v1, light.color.v1
board.toml:11: acme-rgb has no options
board.toml:12: HW-007: acme-rgb also needs the binding red. Write `bind = { red = ..., green = ..., blue = ... }`";
    assert_eq!(refused(&old, PACKAGES), expected);
}

#[test]
fn devices_share_the_places_of_the_chip_with_those_of_auris() {
    let raw =
        "[devices.raw]\ndriver = \"auris-i2c-device\"\nbind = { bus = \"i2c0\" }\naddress = 0x23\n";
    let found = refused(&format!("{ROOM}{raw}"), PACKAGES);
    let text = "board.toml:18: HW-004: raw has the address 0x23 on i2c0, and so has room in line 9";
    assert!(found.starts_with(text), "{found}");
    let found = refused(&format!("{raw}{ROOM}"), PACKAGES);
    let text = "board.toml:17: HW-004: room has the address 0x23 on i2c0, and so has raw in line 9";
    assert!(found.starts_with(text), "{found}");

    let pwm = |n: u32, pin| {
        format!(
            "[devices.p{n}]\ndriver = \"auris-pwm\"\nbind = {{ output = {pin} }}\nfrequency_hz = {}\n",
            50 * n
        )
    };
    let four: String = (1..=4)
        .zip([4, 13, 14, 16])
        .map(|(n, pin)| pwm(n, pin))
        .collect();
    let found = refused(&format!("{four}{LAMP}"), PACKAGES);
    let text = "board.toml:28: HW-010: 1000 Hz would be PWM frequency 5 of this board";
    assert!(found.starts_with(text), "{found}");
    assert_eq!(found.lines().count(), 1, "{found}");
    // An output that the ADC disturbs.
    let row = ROW.replace("34", "36");
    let adc = "[devices.v]\ndriver = \"auris-adc-voltage\"\nbind = { input = 32 }\n";
    let project = try_read(&format!("{row}{adc}"), PACKAGES).unwrap();
    assert!(project.warnings.iter().any(|w| w.code == Some("HW-102")));
}

#[test]
fn a_package_that_cannot_be_used_is_refused_with_the_reason() {
    let driver = "board.toml:11: ";
    for (from, to, message) in [
        (
            "schema = 1\nkind = \"driver\"\nadi = 2\ndevice = \"Lux\"",
            "schema = 1\nkind = \"library\"",
            "acme_lux:10: unknown setting stack_bytes".to_owned(),
        ),
        (
            "[\"esp32\"]",
            "[\"esp32c6\"]",
            format!("{driver}HW-008: the driver acme-lux does not support the chip esp32, only: esp32c6"),
        ),
        (
            "\"sensor.light.v1\", \"sensor.light.continuous.v1\", ",
            "\"sensor.light.v2\", ",
            format!("{driver}this version of Auris knows nothing of what acme-lux provides: sensor.light.v2, sensor.smell.v1. Update Auris"),
        ),
        // Its own file is wrong, and that is where the message points to.
        (
            "device = \"Lux\"",
            "device = \"lux\"",
            "acme_lux:9: device is \"lux\", which cannot be the name of a Rust type".into(),
        ),
        (
            "adi = 2",
            "adi = 3\nsomething = 1",
            "acme_lux:8: the driver was made for version 3 of the driver interface, but this version of Auris knows only 1 and 2. Update Auris".into(),
        ),
    ] {
        assert!(SENSOR.contains(from), "{from}");
        let package = SENSOR.replacen(from, to, 1);
        let found = refused(ROOM, &[("acme_lux", &package)]);
        assert!(found.starts_with(&message), "{message}\nis not in\n{found}");
        assert_eq!(found.lines().count(), 1, "{found}");
    }
    let old = SENSOR
        .split("[package.metadata.auris.options")
        .next()
        .unwrap();
    let old = old
        .replace("adi = 2\ndevice = \"Lux\"", "adi = 1")
        .replace("addresses = [0x10, 0x23]", "");
    let found = refused(ROOM, &[("acme_lux", &old)]);
    let text = "board.toml:11: the driver acme-lux was made for version 1 of the driver interface, and a board file needs version 2";
    assert!(found.starts_with(text), "{found}");
    let library = "[package]\nname = \"acme-lux\"\n[package.metadata.auris]\nschema = 1\nkind = \"library\"\n";
    let found = refused(ROOM, &[("acme_lux", library)]);
    assert_eq!(found, "board.toml:11: the package acme-lux is no driver");
    for plain in [
        "[package]\nname = \"acme-lux\"\n",
        "[package]\nname = \"acme-lux\"\nmetadata.docs.rs = {}\n",
    ] {
        let found = refused(ROOM, &[("acme_lux", plain)]);
        let text = "board.toml:11: the package acme-lux is no driver for Auris: its Cargo.toml has no [package.metadata.auris]";
        assert_eq!(found, text);
    }
    // Two versions, under two names.
    let found = refused(ROOM, &[("acme_lux", SENSOR), ("acme-lux", SENSOR)]);
    assert!(
        found.starts_with("board.toml:11: the project has the package acme-lux twice"),
        "{found}"
    );
}

/// An old Auris with a driver that is only for a newer one.
#[test]
fn a_driver_with_only_new_classes_asks_for_a_new_auris() {
    let newer = SENSOR.replace(".v1\"", ".v2\"");
    let without = ROOM.replace("class = \"sensor.light.v1\"\n", "");
    let text = "board.toml:10: this version of Auris knows nothing of what acme-lux provides: sensor.light.v2, sensor.light.continuous.v2, sensor.smell.v2. Update Auris";
    assert_eq!(refused(&without, &[("acme_lux", &newer)]), text);
    let wanted = ROOM.replace("sensor.light.v1", "sensor.light.v2");
    let text = "board.toml:11: this version of Auris does not know sensor.light.v2. Update Auris";
    assert_eq!(refused(&wanted, &[("acme_lux", &newer)]), text);
}

/// The files of the other packages are not read either.
#[test]
fn a_project_with_only_drivers_of_auris_never_asks_cargo() {
    let light =
        "[devices.a]\nclass = \"light.v1\"\ndriver = \"auris-gpio-led\"\nbind = { output = 4 }\n";
    let open = |file: &str| match file {
        "auris.toml" => Ok("schema = 1\n[app]\nprofile = \"micro\"\nboard = \"b\"\n".into()),
        "b" => Ok(format!("{BOARD}{light}")),
        _ => Err("no such file".to_owned()),
    };
    let sources = Sources::new(&open, &|_| panic!("it asks Cargo"));
    assert!(read_from(&sources).is_ok());
}

/// `auris add` has to work in a project whose board file already names the new driver.
#[test]
fn whoever_adds_the_driver_can_read_the_project_without_it() {
    let light = "[devices.a]\ndriver = \"auris-gpio-led\"\nbind = { output = 4 }\n";
    let open = |file: &str| match file {
        "auris.toml" => Ok("schema = 1\n[app]\nprofile = \"micro\"\nboard = \"b\"\n".into()),
        _ => Ok(format!("{BOARD}{ROOM}{light}")),
    };
    let sources = Sources {
        dependencies: None,
        ..Sources::new(&open, &|_| unreachable!())
    };
    let devices = read_from(&sources).unwrap().board.devices;
    let names: Vec<_> = devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["a"]);
}

#[test]
fn it_says_why_the_packages_cannot_be_found() {
    let open = |file: &str| match file {
        "auris.toml" => Ok("schema = 1\n[app]\nprofile = \"micro\"\nboard = \"b\"\n".into()),
        _ => Ok(format!("{BOARD}{ROOM}")),
    };
    let sources = Sources::new(&open, &|_| Err("Cargo.lock is missing".into()));
    let Problem { line, text, .. } = read_from(&sources).unwrap_err().problems.remove(0);
    assert_eq!(line, Some(11));
    let start = "acme-lux is no driver of Auris itself, and the packages of the project cannot be found: Cargo.lock is missing. If nothing has built this project yet, `auris build`";
    assert!(text.starts_with(start), "{text}");
}

#[test]
fn a_class_also_counts_for_a_driver_of_auris() {
    let device = |class: &str, driver: &str| {
        format!("[devices.a]\nclass = \"{class}\"\ndriver = \"{driver}\"\nbind = {{ output = 4 }}\nfrequency_hz = 50\n")
            .replace(if driver == "auris-pwm" { "" } else { "frequency_hz = 50\n" }, "")
    };
    assert!(try_read(&device("light.v1", "auris-mock-indicator"), &[]).is_ok());
    let found = refused(&device("light.dim.v1", "auris-gpio-led"), &[]);
    let text =
        "board.toml:11: a has to be light.dim.v1, but auris-gpio-led provides only: light.v1";
    assert_eq!(found, text);
    let found = refused(&device("light.v1", "auris-pwm"), &[]);
    let text =
        "board.toml:11: a has to be light.v1, but auris-pwm provides nothing that has a class yet";
    assert_eq!(found, text);
}

/// The rules for the Cargo.toml of a driver of version 2. Each is the sensor above with one change.
#[test]
fn each_rule_for_the_metadata_has_a_failing_example() {
    assert!(matches!(
        Package::read("a", SENSOR.into()).unwrap().kind,
        Kind::Driver {
            module: Some(_),
            ..
        }
    ));
    let gain = "[package.metadata.auris.options.gain]";
    let options = "Auris has a setting with that name for every device";
    for (from, to, line, message) in [
        (
            "device = \"Lux\"",
            "",
            5,
            "device in [package.metadata.auris] is missing",
        ),
        (
            "\"Lux\"",
            "\"L-ux\"",
            9,
            "device is \"L-ux\", which cannot be the name of a Rust type",
        ),
        (
            "\"Lux\"",
            "\"::x::Lux\"",
            9,
            "device is \"::x::Lux\", which",
        ),
        ("\"Lux\"", "\"Lux<u8>\"", 9, "device is \"Lux<u8>\", which"),
        (
            "\"Lux\"",
            "\"Options\"",
            9,
            "device cannot be Options, because",
        ),
        ("\"Lux\"", "\"Self\"", 9, "device cannot be Self, because"),
        (
            "provides = [\"sensor.light.v1\", \"sensor.light.continuous.v1\", \"sensor.smell.v1\"]",
            "",
            5,
            "provides is missing. Say what kind of device this is",
        ),
        // Bindings.
        (
            "bind.bus",
            "bind.type",
            15,
            "\"type\" cannot be the name of a binding. It is a word of Rust",
        ),
        (
            "bind.bus",
            "bind.\"b-us\"",
            15,
            "\"b-us\" cannot be the name of a binding. Start with a letter",
        ),
        (
            "\"i2c\"",
            "\"uart\"",
            16,
            "a driver of version 2 of the driver interface cannot have the type uart, because there is no common trait for it yet. Such a driver has to be part of Auris. The types are: gpio-input, gpio-output, pwm, i2c",
        ),
        (
            "\"i2c\"",
            "\"bit-output\"",
            16,
            "the type bit-output is planned and does not work yet",
        ),
        (
            "\"i2c\"",
            "\"spi\"",
            16,
            "the type spi is planned and does not work yet",
        ),
        (
            "\"i2c\"",
            "\"i3c\"",
            16,
            "there is no type i3c for a binding",
        ),
        ("\"i2c\"", "\"pwm\"", 17, "unknown setting addresses"),
        (
            "\"i2c\"",
            "\"i2c\"\noptional = true",
            17,
            "optional does not work yet with version 2",
        ),
        (
            "\"i2c\"",
            "\"i2c\"\nexclusive = true",
            17,
            "exclusive does not work yet with version 2",
        ),
        (
            "\"i2c\"\naddresses = [0x10, 0x23]",
            "\"gpio-input\"\ninterrupt = true",
            17,
            "interrupt does not work yet with version 2",
        ),
        (
            "addresses = [0x10, 0x23]",
            "",
            15,
            "addresses in [package.metadata.auris.bind.bus] is missing",
        ),
        (
            "[0x10, 0x23]",
            "[]",
            17,
            "addresses in [package.metadata.auris.bind.bus] has to be a list of different numbers from 8 to 119",
        ),
        ("[0x10, 0x23]", "[0x78]", 17, "addresses in"),
        ("[0x10, 0x23]", "[0x23, 0x23]", 17, "addresses in"),
        (
            "[0x10, 0x23]",
            "[0x10]\n[package.metadata.auris.bind.two]\ntype = \"i2c\"\naddresses = [0x11]",
            18,
            "a driver can have only one I2C bus",
        ),
        // The names of options.
        (
            gain,
            "[package.metadata.auris.options.loop]",
            19,
            "\"loop\" cannot be the name of an option. It is a word of Rust",
        ),
        (
            gain,
            "[package.metadata.auris.options.self]",
            19,
            "\"self\" cannot be the name of an option. It is a word of Rust",
        ),
        (
            gain,
            "[package.metadata.auris.options.\"a: 1, b\"]",
            19,
            "\"a: 1, b\" cannot be the name of an option. Start",
        ),
        (
            gain,
            "[package.metadata.auris.options.Gain]",
            19,
            "\"Gain\" cannot be the name of an option. Start",
        ),
        (gain, "[package.metadata.auris.options.class]", 19, options),
        (gain, "[package.metadata.auris.options.driver]", 19, options),
        (gain, "[package.metadata.auris.options.bind]", 19, options),
        (
            gain,
            "[package.metadata.auris.options.address]",
            19,
            options,
        ),
        (gain, "[package.metadata.auris.options.pull]", 19, options),
        (
            gain,
            "[package.metadata.auris.options.active_low]",
            19,
            options,
        ),
        (
            gain,
            "[package.metadata.auris.options.frequency_hz]",
            19,
            options,
        ),
        (
            gain,
            "[package.metadata.auris.options.lux]",
            19,
            "the option lux would be the Rust type Lux, and the driver has that already",
        ),
        (
            gain,
            "[package.metadata.auris.options.options]",
            19,
            "the option options would be the Rust type Options",
        ),
        (
            gain,
            "[package.metadata.auris.options.self_]",
            19,
            "the option self_ would be the Rust type Self",
        ),
        (
            gain,
            "[package.metadata.auris.options.gain_]\ntype = \"choice\"\nvalues = [\"a\"]\n[package.metadata.auris.options.gain]",
            22,
            "the option gain would be the Rust type Gain",
        ),
        // Their values.
        (
            "\"choice\"",
            "\"list\"",
            20,
            "there is no type list for an option. The types are: flag, choice, number, size",
        ),
        (
            "\"half-lux\"",
            "\"half lux\"",
            21,
            "the value \"half lux\" is no word in small letters",
        ),
        (
            "\"half-lux\"",
            "\"\u{e4}\"",
            21,
            "the value \"\u{e4}\" is no word in small letters",
        ),
        (
            "\"half-lux\"",
            "\"\"",
            21,
            "the value \"\" is no word in small letters",
        ),
        (
            "\"half-lux\"",
            "\"self\"",
            21,
            "the value \"self\" is a word of Rust",
        ),
        (
            "\"half-lux\"",
            "\"eighth\"",
            21,
            "the value \"eighth\" is there twice",
        ),
        (
            "\"half-lux\"",
            "\"eighth_\"",
            21,
            "the value \"eighth_\" is there twice, or looks the same in Rust",
        ),
        (
            "values = [\"eighth\", \"half-lux\"]",
            "",
            19,
            "values in [package.metadata.auris.options.gain] is missing",
        ),
        (
            "default = \"eighth\"",
            "default = \"ninth\"",
            22,
            "default is ninth, but the values are: eighth, half-lux",
        ),
        ("default = \"eighth\"", "min = 1", 22, "unknown setting min"),
        (
            "= 100",
            "= 99",
            27,
            "default is 99, but the numbers are: 25, 50, 100",
        ),
        (
            "50, 100]",
            "50, 50]",
            26,
            "one_of in [package.metadata.auris.options.exposure_ms] has to be a list of different numbers",
        ),
        ("default = 100", "max = 100", 27, "unknown setting max"),
        (
            "min = 1\nmax = 16",
            "max = 16",
            29,
            "min in [package.metadata.auris.options.average] is missing",
        ),
        (
            "max = 16",
            "max = 0",
            32,
            "max in [package.metadata.auris.options.average] has to be a number from 1 to",
        ),
        (
            "max = 16",
            "max = 16\ndefault = 17",
            33,
            "default in [package.metadata.auris.options.average] has to be a number from 1 to 16",
        ),
        (
            "\"flag\"",
            "\"flag\"\ndefault = 0",
            36,
            "default in [package.metadata.auris.options.inverted] has to be true or false",
        ),
        (
            "= 8",
            "= 65",
            41,
            "default in [package.metadata.auris.options.keep] has to be a number from 1 to 64",
        ),
        ("max = 64", "one_of = [1]", 40, "unknown setting one_of"),
    ] {
        assert!(SENSOR.contains(from), "{from}");
        let error = match Package::read("a", SENSOR.replacen(from, to, 1)) {
            Ok(_) => panic!("accepted: {to}"),
            Err(problem) => problem,
        };
        assert_eq!(error.line, Some(line), "{error}");
        assert!(
            error.text.contains(message),
            "{message}\nis not in\n{error}"
        );
    }
}
