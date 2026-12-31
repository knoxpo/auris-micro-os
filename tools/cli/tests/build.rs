//! What `auris build` refuses before it compiles anything. It gets a stand-in for the
//! compiler, so these tests run without the ESP32 toolchain. scripts/project_test.sh runs
//! real builds.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Output,
};

const SETTINGS: &str = "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n";
const BOARD: &str = "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n";
const RIGHT_VERSION: &str = "echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.0)'";

/// A project with these two files, and a `rustup` that runs this shell command.
fn project(test: &str, settings: &str, board: &str, rustup: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("build-{test}"));
    let _ = fs::remove_dir_all(&folder);
    for part in ["boards", "bin", "src"] {
        fs::create_dir_all(folder.join(part)).unwrap();
    }
    fs::write(folder.join("auris.toml"), settings).unwrap();
    fs::write(folder.join("boards/device.toml"), board).unwrap();
    let program = folder.join("bin/rustup");
    fs::write(&program, format!("#!/bin/sh\n{rustup}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

fn build(folder: &Path, args: &[&str]) -> Output {
    common::auris(folder)
        .env("PATH", folder.join("bin"))
        .arg("build")
        .args(args)
        .output()
        .unwrap()
}

#[track_caller]
fn assert_fails(output: &Output, code: i32, message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(message), "{message:?} is not in {text:?}");
}

#[test]
fn wrong_usage() {
    let folder = project("usage", SETTINGS, BOARD, "exit 1");
    for arg in ["--debug", "device", "--locked=yes"] {
        assert_fails(
            &build(&folder, &[arg]),
            2,
            &format!("`build` does not take {arg}"),
        );
    }
    let output = build(Path::new("/"), &[]);
    assert_fails(&output, 2, "there is no auris.toml in / or above it");
    let output = build(&folder, &["--colour", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.starts_with(br#"{"ok":false,"exit_code":2,"#));
    assert!(output.stderr.is_empty());
}

#[test]
fn wrong_settings() {
    for (from, to, message) in [
        (
            "schema = 1",
            "schema = 2",
            "auris.toml:1: this file has schema = 2, but this version of Auris knows only 1",
        ),
        ("schema = 1", "", "auris.toml: schema is missing"),
        (
            "schema = 1",
            "schema =",
            "auris.toml:1: this is not valid TOML",
        ),
        (
            "[app]",
            "[apps]",
            "unknown setting apps. The settings there are: schema, build_scripts, app, services",
        ),
        (
            "[app]",
            "build_scripts = \"allow\"\n[app]",
            "auris.toml:2: build_scripts is allow, but only \"refuse\" is known",
        ),
        (
            "[app]",
            "build_scripts = false\n[app]",
            "auris.toml:2: build_scripts has to be text in quotes",
        ),
        // Behind [app], it would belong to that.
        (
            "profile =",
            "build_scripts = \"refuse\"\nprofile =",
            "auris.toml:3: unknown setting build_scripts in [app]",
        ),
        ("profile =", "version =", "unknown setting version in [app]"),
        (
            "profile = \"micro\"",
            "",
            "auris.toml:2: profile in [app] is missing",
        ),
        (
            "\"micro\"",
            "\"edge\"",
            "auris.toml:3: the profile edge is planned",
        ),
        (
            "\"micro\"",
            "\"tiny\"",
            "auris.toml:3: there is no profile tiny",
        ),
        (
            "\"micro\"",
            "3",
            "auris.toml:3: profile in [app] has to be text",
        ),
        (
            "device.toml",
            "pump.toml",
            "boards/pump.toml: cannot read this file",
        ),
    ] {
        assert!(SETTINGS.contains(from));
        let folder = project("settings", &SETTINGS.replacen(from, to, 1), BOARD, "exit 1");
        assert_fails(&build(&folder, &[]), 1, message);
    }
    for (board, message) in [
        ("", "boards/device.toml: schema is missing"),
        ("schema = 1", "boards/device.toml: [board] is missing"),
        (
            "schema = 1\n[board]\n",
            "boards/device.toml:2: target in [board] is missing",
        ),
        (
            "schema = 1\n[board]\ntarget = \"esp8266\"\n",
            "boards/device.toml:3: there is no target esp8266. The targets are: esp32-wroom-32",
        ),
    ] {
        let folder = project("settings", SETTINGS, board, "exit 1");
        assert_fails(&build(&folder, &[]), 1, message);
    }
}

/// tools/board has the tests of each check.
#[test]
fn a_wrong_board() {
    let light = |pin| {
        format!("{BOARD}[devices.a]\ndriver = \"auris-gpio-led\"\nbind = {{ output = {pin} }}\n")
    };
    let folder = project("board", SETTINGS, &light(34), "exit 1");
    let message = "error: boards/device.toml:7: HW-001: output of a has to drive GPIO34";
    assert_fails(&build(&folder, &[]), 1, message);
    let output = build(&folder, &["--json"]);
    let text = String::from_utf8_lossy(&output.stdout);
    let problem = r#""problems":[{"file":"boards/device.toml","line":7,"code":"HW-001","text":""#;
    assert!(text.contains(problem), "{text}");

    // Only a warning, so the build goes on, to a compiler that is not there.
    let folder = project("board", SETTINGS, &light(12), "exit 1");
    let output = build(&folder, &[]);
    assert_fails(&output, 1, "warning: boards/device.toml:7: HW-101: ");
    assert_fails(&output, 1, "error: ");
    // JSON has the warning too when a later step fails.
    let warning = r#""warnings":[{"file":"boards/device.toml","line":7,"code":"HW-101","text":""#;
    let output = build(&folder, &["--json"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with(r#"{"ok":false,"#), "{text}");
    assert!(text.contains(warning), "{text}");

    // A problem does not hide the warning.
    let both = light(12) + "[devices.b]\ndriver = \"auris-gpio-led\"\nbind = { output = 34 }\n";
    let folder = project("board", SETTINGS, &both, "exit 1");
    let output = build(&folder, &[]);
    assert_fails(&output, 1, "warning: boards/device.toml:7: HW-101: ");
    assert_fails(&output, 1, "error: boards/device.toml:10: HW-001: ");
    let output = build(&folder, &["--json"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(warning), "{text}");
    assert!(text.contains(r#""line":10,"code":"HW-001""#), "{text}");
}

#[test]
fn a_missing_or_wrong_compiler() {
    let missing = "echo \"error: toolchain 'esp' is not installed\" >&2; exit 1";
    let old = "echo 'rustc 1.99.0-nightly (0123 2026-09-01) (1.99.0.0)'";
    // Another version that only begins the same way.
    let longer = "echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.01)'";
    for (rustup, message) in [
        (
            missing,
            "the Rust compiler for the ESP32 1.100.0.0 with GCC 16.1.0_20260609 is not on this computer, from the Auris release. Run `auris setup`",
        ),
        (
            old,
            "needs version 1.100.0.0 of the Rust compiler for the ESP32, but the `esp` toolchain is: rustc 1.99.0",
        ),
        (longer, "needs version 1.100.0.0"),
        // The version is right, but there is no linker beside it.
        (RIGHT_VERSION, "the linker xtensa-esp32-elf-gcc is not in"),
    ] {
        let folder = project("compiler", SETTINGS, BOARD, rustup);
        // Also from a folder inside the project.
        for inside in ["", "src"] {
            let output = common::auris(&folder.join(inside))
                .env("PATH", folder.join("bin"))
                .arg("build")
                .output()
                .unwrap();
            assert_fails(&output, 1, message);
        }
    }
    let folder = project("compiler", SETTINGS, BOARD, "exit 1");
    fs::remove_file(folder.join("bin/rustup")).unwrap();
    assert_fails(
        &build(&folder, &[]),
        1,
        "rustup is not installed, or its folder is not in PATH",
    );
}
