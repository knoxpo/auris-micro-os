//! Every rule for the metadata of a package has at least one example that passes and one that does
//! not. Each is the package below with one change.

use auris_board::{
    Interface, Kind, PROFILES, Package, Part, SETTINGS, TARGETS, Target, check_packages, lines,
    read_with,
};

const DRIVER: &str = r#"[package]
name = "pressure"
version = "1.0.0"

[package.metadata.auris]
schema = 1
kind = "driver"
targets = ["esp32-wroom-32"]
profiles = ["micro"]
uses = ["clock.v2"]
bind = { bus = "i2c" }
stack_bytes = 200
buffer_bytes = 16
heap = false
"#;
const HEAD: &str = "[package]\nname = \"clock\"\n[package.metadata.auris]\nschema = 1\n";
const APP: &str = "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n";

/// The ESP32 module, with this change in its file.
fn target(from: &str, to: &str) -> Target {
    let (id, text) = TARGETS[0];
    assert!(text.contains(from));
    let text = text.replace(from, to);
    let open = |file: &str| match file {
        SETTINGS => Ok(APP.to_owned()),
        _ => Ok(format!(
            "schema = 1\n[board]\nname = \"x\"\ntarget = \"{id}\"\n"
        )),
    };
    let project = read_with(open, &[(id, &text)]);
    project
        .unwrap_or_else(|r| panic!("{}", lines(&r.problems)))
        .target
}

/// Checks these files, named a, b and so on, in a project for this target and the profile micro.
fn check_for(target: &Target, files: &[&str]) -> String {
    let names = &["a", "b", "c"][..files.len()];
    let open = |name: &str| {
        let i = names.iter().position(|n| *n == name).unwrap();
        Ok(files[i].to_owned())
    };
    let micro = PROFILES.iter().find(|p| p.id == "micro").unwrap();
    lines(&check_packages(names, open, target, micro))
}

fn check(files: &[&str]) -> String {
    check_for(&target("", ""), files)
}

/// Without a line, takes it from the place of the change.
#[track_caller]
fn refused(target: &Target, from: &str, to: &str, message: &str) {
    assert!(DRIVER.contains(from), "{from}");
    let line = 1 + DRIVER.split(from).next().unwrap().matches('\n').count();
    let found = check_for(target, &[&DRIVER.replacen(from, to, 1)]);
    let expected = match message.strip_prefix("5:") {
        // Of something that is gone, the line of [package.metadata.auris].
        Some(message) => format!("a:5:{message}"),
        None => format!("a:{line}: {message}"),
    };
    assert!(
        found.starts_with(&expected),
        "{expected}\nis not in\n{found}"
    );
    assert_eq!(found.lines().count(), 1);
}

#[test]
fn each_rule_has_a_passing_and_a_failing_example() {
    let esp32 = target("", "");
    assert_eq!(check(&[DRIVER]), "");
    // What is replaced, by something that passes, by something that does not, and the message.
    for (from, good, bad, message) in [
        (
            "schema = 1",
            "schema = 1 # x",
            "schema = 2",
            "this file has schema = 2 in [package.metadata.auris], but this version of Auris knows only 1. Use a version of the package",
        ),
        (
            "schema = 1",
            "schema = 0x1",
            "",
            "5: schema in [package.metadata.auris] is missing. Add `schema = 1`",
        ),
        (
            "schema = 1",
            "schema = 1",
            "schema = \"1\"",
            "schema in [package.metadata.auris] has to be a number",
        ),
        (
            "version = \"1.0.0\"",
            "version.workspace = true",
            "version =",
            "this is not valid TOML",
        ),
        (
            "heap = false",
            "",
            "heap = 0",
            "heap in [package.metadata.auris] has to be true or false",
        ),
        (
            "heap = false",
            "heap = true",
            "",
            "5: heap in [package.metadata.auris] is missing",
        ),
        (
            "heap = false",
            "heap = true",
            "heaps = 1\nheap = false",
            "unknown setting heaps",
        ),
        (
            "kind = \"driver\"",
            "",
            "",
            "5: kind in [package.metadata.auris] is missing",
        ),
        (
            "\"driver\"",
            "",
            "\"tool\"",
            "the kind tool is planned and does not work yet. The kinds are: driver, service, library, board",
        ),
        ("\"driver\"", "", "\"drivers\"", "there is no kind drivers"),
        (
            "targets = [\"esp32-wroom-32\"]",
            "",
            "targets = []",
            "targets in [package.metadata.auris] has to be a list of texts",
        ),
        (
            "[\"esp32-wroom-32\"]",
            "",
            "\"esp32-wroom-32\"",
            "targets in [package.metadata.auris] has to be a list of texts",
        ),
        (
            "[\"esp32-wroom-32\"]",
            "",
            "[\"esp32-wroom-32\", \"esp99\"]",
            "there is no target esp99. The targets are: esp32-wroom-32",
        ),
        (
            "[\"micro\"]",
            "[\"edge\", \"micro\"]",
            "[\"edge\", \"nano\"]",
            "HW-008: the package pressure does not support the profile micro of this project, only: edge, nano",
        ),
        (
            "[\"micro\"]",
            "[\"micro\", \"nano\"]",
            "[\"micro\", \"tiny\"]",
            "there is no profile tiny. The profiles are: nano, lite, micro",
        ),
        (
            "clock.v2",
            "motor.telemetry.v12",
            "clock",
            "clock is no interface",
        ),
        (
            "{ bus = \"i2c\" }",
            "{ input = \"analog\", output = \"output\" }",
            "{ bus = \"can\" }",
            "bus cannot be bound to can. A driver can be bound to: input, output, analog, i2c",
        ),
        (
            "{ bus = \"i2c\" }",
            "{ input = \"input\" }",
            "{}",
            "bind is empty",
        ),
        (
            "{ bus = \"i2c\" }",
            "{ input = \"input\" }",
            "\"i2c\"",
            "package.metadata.auris.bind has to be a table",
        ),
        (
            "bind = { bus = \"i2c\" }",
            "bind.bus = \"i2c\"",
            "",
            "5: [package.metadata.auris.bind] is missing",
        ),
        (
            "stack_bytes = 200",
            "stack_bytes = 0",
            "stack_bytes = -1",
            "stack_bytes in [package.metadata.auris] has to be a number from 0",
        ),
        (
            "stack_bytes = 200",
            "stack_bytes = 0",
            "",
            "5: stack_bytes in [package.metadata.auris] is missing",
        ),
        (
            "buffer_bytes = 16",
            "buffer_bytes = 0",
            "",
            "5: buffer_bytes in [package.metadata.auris] is missing",
        ),
    ] {
        refused(&esp32, from, bad, message);
        if !good.is_empty() {
            assert_eq!(check(&[&DRIVER.replacen(from, good, 1)]), "", "{good}");
        }
    }
    // The settings that may be missing.
    for setting in ["targets", "profiles", "uses"] {
        let rest: Vec<_> = DRIVER.lines().filter(|l| !l.starts_with(setting)).collect();
        assert_eq!(rest.len() + 1, DRIVER.lines().count());
        assert_eq!(check(&[&rest.join("\n")]), "", "{setting}");
    }
}

/// There is only one real target, so these need others.
#[test]
fn a_package_has_to_fit_the_target() {
    let mut other = target("", "");
    other.id = "other".into();
    let message = "HW-008: the package pressure does not support the target other of this project, only: esp32-wroom-32";
    refused(&other, "targets", "targets", message);

    let no_bus = target("type = \"i2c\"", "type = \"spi\"");
    let message =
        "HW-008: the package pressure needs an I2C bus, but the target esp32-wroom-32 has none";
    refused(&no_bus, "bind", "bind", message);
    let analog = DRIVER.replace("\"i2c\"", "\"analog\"");
    assert_eq!(check_for(&no_bus, &[&analog]), "");

    let no_adc = target("adc1 = [32, 33, 34, 35, 36, 39]", "adc1 = []");
    let message = "a:11: HW-008: the package pressure needs an analog input";
    assert!(check_for(&no_adc, &[&analog]).starts_with(message));
    assert_eq!(check_for(&no_adc, &[DRIVER]), "");
}

#[test]
fn two_packages_have_to_speak_the_same_version() {
    let clock = |versions| format!("{HEAD}kind = \"service\"\nprovides = {versions}\n");
    let (old, right) = (clock("[\"clock.v1\"]"), clock("[\"clock.v2\"]"));
    let message =
        "a:10: the package pressure uses clock.v2, but clock provides clock.v1. Use versions";
    assert!(check(&[DRIVER, &old]).starts_with(message));
    for good in [
        &[DRIVER, &right][..],
        &[DRIVER, &clock("[\"clock.v1\", \"clock.v2\"]")],
        &[DRIVER, &old, &right],
        // Another interface. The program itself may have the clock.
        &[DRIVER, &clock("[\"clock.alarm.v1\"]")],
    ] {
        assert_eq!(check(good), "");
    }
}

#[test]
fn each_kind_has_its_own_settings() {
    let one = "targets = [\"esp32-wroom-32\"]\n";
    for (kind, more, message) in [
        ("service", "uses = [\"a.v1\"]\n", ""),
        ("library", "", ""),
        ("board", one, ""),
        (
            "library",
            "heap = true\n",
            ":6: unknown setting heap in [package.metadata.auris]. The settings there are: schema, kind, targets, profiles, provides, uses",
        ),
        (
            "board",
            "targets = [\"esp32-wroom-32\"]\nuses = [\"a.v1\"]\n",
            ":7: unknown setting uses",
        ),
        ("board", "", ":3: a board is built around one target"),
    ] {
        let found = check(&[&format!("{HEAD}kind = \"{kind}\"\n{more}")]);
        match message {
            "" => assert_eq!(found, "", "{kind}"),
            _ => assert!(found.starts_with(&format!("a{message}")), "{found}"),
        }
    }
}

#[test]
fn interfaces_have_one_way_to_write_them() {
    let read = |text: &str| {
        let text = DRIVER.replace("clock.v2", text);
        Package::read("a", text).map(|p| p.uses)
    };
    let one = |name: &str, version| {
        let name = name.into();
        vec![Interface { name, version }]
    };
    assert_eq!(read("clock.v2").unwrap(), one("clock", 2));
    assert_eq!(
        read("motor.telemetry_2.v10").unwrap(),
        one("motor.telemetry_2", 10)
    );
    for wrong in [
        "clock",
        "clock.2",
        "clock.v",
        "clock.v0",
        "clock.v01",
        "clock.v+1",
        "clock.v1.2",
        ".v1",
        "Clock.v1",
        "a..b.v1",
        "2d.v1",
        "a b.v1",
        "clock.v99999999999",
    ] {
        assert!(read(wrong).is_err(), "{wrong}");
    }
}

/// One line for each package, and no other problem hides it.
#[test]
fn every_wrong_package_is_reported() {
    let wrong = DRIVER.replace("[\"micro\"]", "[\"edge\"]");
    let found = check(&[&wrong, "[package]\nname = \"x\"\n", &wrong]);
    let starts: Vec<_> = found.lines().map(|l| &l[..5]).collect();
    assert_eq!(starts, ["b:1: ", "a:9: ", "c:9: "], "{found}");
}

#[test]
fn everything_in_the_file_is_read() {
    let package = Package::read("a", DRIVER.to_owned()).unwrap();
    assert_eq!(package.name, "pressure");
    assert_eq!(package.targets, ["esp32-wroom-32"]);
    assert_eq!(package.profiles, ["micro"]);
    let expected = Kind::Driver {
        bind: vec![("bus".into(), Part::I2c)],
        stack_bytes: 200,
        buffer_bytes: 16,
        heap: false,
    };
    assert_eq!(package.kind, expected);
}
