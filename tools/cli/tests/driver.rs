//! `auris driver` as a person or a script would use it. scripts/driver_pages_test.py also builds each new driver.
#![cfg(unix)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// An empty folder for one test.
fn empty(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("driver-{test}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn auris(folder: &Path, words: &str) -> Output {
    let words = words.split_whitespace();
    common::auris(folder).args(words).output().unwrap()
}

/// Refused as wrong usage, with this in the message, and nothing written.
fn assert_refused(folder: &Path, words: &str, message: &str) {
    let before = fs::read_dir(folder).unwrap().count();
    let output = auris(folder, words);
    let text = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{words}: {output:?}");
    assert!(text.contains(message), "{message:?} is not in {text:?}");
    assert_eq!(fs::read_dir(folder).unwrap().count(), before, "{words}");
}

#[test]
fn it_writes_a_package() {
    let folder = empty("package");
    let words = format!("driver new acme-opt3001 --kind light-sensor --os-path {REPOSITORY}");
    let output = auris(&folder, &words);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.starts_with("Created acme-opt3001\n"), "{said}");
    let read = |file: &str| fs::read_to_string(folder.join("acme-opt3001").join(file)).unwrap();
    assert!(read("Cargo.toml").contains("device = \"Opt3001\""));
    assert!(read("src/lib.rs").contains("pub struct Opt3001<B, T>"));
    assert!(read("README.md").contains("driver = \"acme-opt3001\""));
    assert_refused(&folder, &words, "acme-opt3001 exists already");
}

#[test]
fn json_names_the_files() {
    let folder = empty("json");
    let words = format!("driver new acme-lumen --kind c --json --os-path {REPOSITORY}");
    let output = auris(&folder, &words);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["kind"], "c");
    for file in json["files"].as_array().unwrap() {
        let file = folder.join("acme-lumen").join(file.as_str().unwrap());
        assert!(file.is_file(), "{}", file.display());
    }
}

#[test]
fn wrong_usage_writes_nothing() {
    let folder = empty("refused");
    let os = format!("--os-path {REPOSITORY}");
    for (words, message) in [
        ("driver new --kind light".to_owned(), "the name is missing"),
        (
            "driver new acme-x".into(),
            "--kind is missing. The kinds are: light, dimmable-light, light-sensor, i2c, spi, c",
        ),
        (
            format!("driver new acme-x --kind lihgt {os}"),
            "there is no kind lihgt. Did you mean light?",
        ),
        (
            format!("driver new auris-x --kind light {os}"),
            "such as acme-x",
        ),
        (
            format!("driver new Acme --kind light {os}"),
            "cannot be a driver name",
        ),
        (
            format!("driver new match --kind light {os}"),
            "such as match-driver",
        ),
        ("driver new acme-x --kind light".into(), "Add --os-path"),
        ("driver test".into(), "there is no driver in"),
    ] {
        assert_refused(&folder, &words, message);
    }
}

#[test]
fn a_test_needs_a_driver_with_right_settings() {
    let folder = empty("settings");
    let write = |text: &str| fs::write(folder.join("Cargo.toml"), text).unwrap();
    write("[package]\nname = \"device\"\nversion = \"0.1.0\"\n");
    assert_refused(&folder, "driver test", "use `auris test`");
    write(
        "[package]\nname = \"acme-x\"\nversion = \"0.1.0\"\n\n[package.metadata.auris]\nschema = 1\nkind = \"driver\"\nadi = 9\n",
    );
    let output = auris(&folder, "driver test");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("Cargo.toml:8"), "{text}");
}
