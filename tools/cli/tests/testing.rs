//! What `auris test` and `auris bench` refuse before they build anything. scripts/project_test.sh runs
//! them with real builds, on a stand-in for the board and in the emulator.
#![cfg(unix)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
};

fn project(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("testing-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    write(
        &folder,
        "auris.toml",
        "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n",
    );
    write(&folder, "Cargo.toml", "[package]\nname = \"device\"\n");
    folder
}

fn write(folder: &Path, file: &str, text: &str) {
    let file = folder.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

#[track_caller]
fn refuses(folder: &Path, args: &[&str], message: &str) {
    let output = common::auris(folder)
        .args(args)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{output:?}");
    assert!(text.contains(message), "{message:?} is not in {text:?}");
}

#[test]
fn every_file_needs_its_lines_and_a_name_has_to_be_one_of_them() {
    let folder = project("lines");
    refuses(&folder, &["test"], "there is no test here");
    refuses(&folder, &["bench"], "there is no bench here");

    write(&folder, "tests/queue.rs", "");
    write(&folder, "tests/big/main.rs", "");
    // Not programs of their own.
    write(&folder, "tests/big/part.rs", "");
    write(&folder, "tests/shared/mod.rs", "");
    let needs = "needs these lines in Cargo.toml";
    refuses(&folder, &["test", "queue"], needs);
    refuses(
        &folder,
        &["test", "queue"],
        "name = \"queue\"\nharness = false",
    );
    refuses(&folder, &["test"], "tests/big needs these lines");
    refuses(&folder, &["test", "quee"], "Did you mean queue?");
    refuses(&folder, &["test", "quee"], "There is big, queue");

    // With its lines, under another name than the file, it goes on to the emulator.
    write(
        &folder,
        "Cargo.toml",
        "[package]\nname = \"device\"\n[[test]]\nname = \"one\"\npath = \"tests/queue.rs\"\nharness = false\n\
         [[test]]\nname = \"big\"\nharness = false\n",
    );
    refuses(
        &folder,
        &["test", "--emulator"],
        "Run `auris setup emulator`",
    );
    refuses(&folder, &["test", "queue"], "there is no test queue");
}

#[test]
fn an_old_build_script_and_options_that_do_not_go_together_are_refused() {
    let folder = project("options");
    write(&folder, "tests/queue.rs", "");
    write(
        &folder,
        "Cargo.toml",
        "[package]\nname = \"device\"\n[[test]]\nname = \"queue\"\nharness = false\n",
    );
    write(
        &folder,
        "build.rs",
        "fn main() { println!(\"cargo:rustc-link-arg-bins=-nostartfiles\"); }",
    );
    refuses(&folder, &["test"], "cargo:rustc-link-arg=");
    refuses(
        &folder,
        &["test", "--emulator", "--port", "x"],
        "--emulator needs no board",
    );
    refuses(
        &folder,
        &["test", "--seconds", "0"],
        "not a whole number above 0",
    );
    refuses(&folder, &["bench", "--emulator"], "--emulator");
}
