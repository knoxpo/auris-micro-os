//! What `auris doctor` says when something is missing. It gets stand-ins for the programs, so
//! that each can be taken away. scripts/project_test.sh runs it with the real ones.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Output,
};

use serde_json::Value;

/// Each FAKE variable replaces one answer.
const RUSTUP: &str = r#"[ "$RUSTUP_AUTO_INSTALL" = 0 ] || { echo "this installs Rust" >&2; exit 1; }
case "$*" in
  --version) echo 'rustup 1.29.3 (2026-11-02)' ;;
  "run 1.100.1 rustc --version") eval "${FAKE_HOST:-echo 'rustc 1.100.1 (20ddd0171 2026-11-25)'}" ;;
  "run esp rustc --version") eval "${FAKE_ESP:-echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.0)'}" ;;
  "show active-toolchain") echo "${FAKE_ACTIVE:-esp} (because of a file)" ;;
  "run esp rustc --print=sysroot") echo "$HERE/sysroot" ;;
  "run esp cargo metadata "*)
    echo "$GIT_TERMINAL_PROMPT $GIT_ASKPASS $SSH_ASKPASS $SSH_ASKPASS_REQUIRE" >"$HERE/asking"
    lock=${*##*lockfile-path=\"}
    echo changed >>"${lock%\"}"
    if [ -n "$FAKE_CARGO" ]; then printf "$FAKE_CARGO" >&2; exit 101; fi
    /bin/cat "$HERE/metadata.json" ;;
  *) echo "unexpected: $*" >&2; exit 1 ;;
esac"#;

/// Like the output of espflash 4.7.0 with a real board.
const ESPFLASH: &str = r#"if [ "$1" = --version ]; then echo "espflash ${FAKE_VERSION:-4.7.0}"; exit; fi
echo "$@" >>"$HERE/log"
if [ -n "$FAKE_ERROR" ]; then printf "Error:   \303\227 $FAKE_ERROR\n" >&2; exit 1; fi
echo "Chip type:         esp32 (revision v${FAKE_REVISION:-3.1})"
echo "Crystal frequency: 40 MHz"
echo "Flash size:        ${FAKE_SIZE:-4MB}"
echo "MAC address:       00:11:22:33:44:55""#;

const LINKER: &str = "sysroot/xtensa-esp-elf/1/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc";
const NOT_INSTALLED: &str = "echo \"error: toolchain is not installed\nhelp: x\" >&2; exit 1";

struct Test {
    folder: PathBuf,
}

impl Test {
    /// Everything is in place: the programs in `bin`, and a project in `device`.
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("doctor-{name}"));
        let _ = fs::remove_dir_all(&folder);
        for (name, text) in [("rustup", RUSTUP), ("espflash", ESPFLASH), ("cc", "")] {
            let here = folder.display();
            let file = format!("bin/{name}");
            write(
                &folder.join(&file),
                &format!("#!/bin/sh\nHERE='{here}'\n{text}\n"),
            );
            let mode = fs::Permissions::from_mode(0o755);
            fs::set_permissions(folder.join(file), mode).unwrap();
        }
        let test = Self { folder };
        let system = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        test.metadata(system.canonicalize().unwrap().to_str().unwrap(), "null");
        for (file, text) in [
            ("port", ""),
            ("device/Cargo.lock", "as before"),
            (
                "device/auris.toml",
                "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n",
            ),
            (
                "device/boards/device.toml",
                "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n",
            ),
        ] {
            write(&test.folder.join(file), text);
        }
        common::program(&test.folder.join(LINKER), common::GCC);
        // As a toolchain in rustup.
        fs::create_dir_all(test.folder.join("rustup/toolchains")).unwrap();
        let esp = test.folder.join("rustup/toolchains/esp");
        std::os::unix::fs::symlink(test.folder.join("sysroot"), esp).unwrap();
        test
    }

    /// The project uses the Auris in this folder. `source` is JSON.
    fn metadata(&self, system: &str, source: &str) {
        let text = format!(
            r#"{{"packages":[{{"id":"auris","name":"auris-os","version":"0.0.9","source":{source},"manifest_path":"{system}/crates/auris/Cargo.toml"}}]}}"#
        );
        write(&self.folder.join("metadata.json"), &text);
    }

    fn remove(&self, file: &str) {
        fs::remove_file(self.folder.join(file)).unwrap();
    }

    /// Runs `doctor` in this folder of the test, with these changes to the environment.
    fn run(&self, folder: &str, args: &[&str], changes: &[(&str, &str)]) -> Output {
        let mut command = common::auris(&self.folder.join(folder));
        command.env("PATH", self.folder.join("bin"));
        command.env("RUSTUP_HOME", self.folder.join("rustup"));
        command.env("AURIS_HOME", self.folder.join("home"));
        // `doctor` has to set this itself.
        command.env_remove("RUSTUP_AUTO_INSTALL");
        // `doctor` must not take the port from here.
        command.env("AURIS_PORT", self.folder.join("port"));
        command.envs(changes.iter().copied());
        command.arg("doctor").args(args).output().unwrap()
    }

    fn port(&self) -> String {
        format!("--port={}", self.folder.join("port").display())
    }

    /// How often a board was contacted.
    fn contacts(&self) -> usize {
        let log = fs::read_to_string(self.folder.join("log")).unwrap_or_default();
        log.lines().count()
    }
}

fn write(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// Exactly these checks fail or are skipped, and this text is in the output.
#[track_caller]
fn assert_fails(output: &Output, code: i32, failed: &[&str], skipped: &[&str], message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    let names = |state: &str| -> Vec<String> {
        let lines = text.lines().filter(|line| line.starts_with(state));
        lines.map(|line| line[9..26].trim().to_owned()).collect()
    };
    assert_eq!(names("FAILED "), failed, "{text}");
    assert_eq!(names("skipped "), skipped, "{text}");
    assert!(text.contains(message), "{message:?} is not in {text:?}");
    let summary = format!("error: problems found with: {}\n", failed.join(", "));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.ends_with(&summary), "{error}");
}

#[test]
fn everything_is_in_place() {
    let test = Test::new("good");
    let output = test.run("", &[], &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("ok       ESP32 compiler    1.100.0.0, from the Auris release\nok       ESP32 linker      GCC 16.1.0_20260609\n"));
    assert!(text.contains("USB adapters: ") && text.contains("No board was contacted"));
    assert!(!text.contains("Auris source"), "{text}");
    assert!(text.ends_with("No problems found\n"), "{text}");

    // Also from a folder inside the project.
    for folder in ["device", "device/boards"] {
        let output = test.run(folder, &[], &[]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("profile micro, target esp32-wroom-32"));
        assert!(text.contains("Auris release     local copy in /"), "{text}");
    }
    // Cargo got a copy of this file, and no way to ask for a password.
    let lock = fs::read_to_string(test.folder.join("device/Cargo.lock")).unwrap();
    assert_eq!(lock, "as before");
    let asking = fs::read_to_string(test.folder.join("asking")).unwrap();
    assert_eq!(asking, "0 false false force\n");
    assert_eq!(test.contacts(), 0);
}

#[test]
fn each_missing_or_wrong_program_is_named() {
    let test = Test::new("programs");
    let old = "echo 'rustc 1.99.0 (0123 2026-09-01) (1.99.0.0)'";
    let after_compiler = &["ESP32 linker", "Auris source", "Auris release"][..];
    for (changes, failed, skipped, message) in [
        (
            ("FAKE_HOST", NOT_INSTALLED),
            "Rust",
            &[][..],
            "Rust for this computer does not run: error: toolchain is not installed. Run `auris setup`",
        ),
        (
            ("FAKE_HOST", old),
            "Rust",
            &[],
            "needs Rust 1.100.1 for this computer, but rustup gives: rustc 1.99.0",
        ),
        (
            ("FAKE_ESP", NOT_INSTALLED),
            "ESP32 compiler",
            after_compiler,
            "for the ESP32 does not run: error: toolchain is not installed. Run `auris setup`",
        ),
        (
            ("FAKE_ESP", old),
            "ESP32 compiler",
            after_compiler,
            "needs version 1.100.0.0 of the Rust compiler for the ESP32",
        ),
        (
            ("FAKE_VERSION", "4.7.1"),
            "espflash",
            &[],
            "needs espflash 4.7.0, but the one in PATH says: espflash 4.7.1. Run `auris setup`",
        ),
    ] {
        let output = test.run("device", &[], &[changes]);
        assert_fails(&output, 1, &[failed], skipped, message);
    }

    test.remove(LINKER);
    let output = test.run("device", &[], &[]);
    let message = "the linker xtensa-esp32-elf-gcc is not in";
    assert_fails(&output, 1, &["ESP32 linker"], &[], message);

    // Before anything is installed.
    test.remove("bin/espflash");
    test.remove("bin/rustup");
    let output = test.run("", &[&test.port()], &[]);
    let message = "rustup is not installed, or its folder is not in PATH. Run `auris setup`";
    assert_fails(
        &output,
        1,
        &["rustup", "espflash"],
        &["Rust", "ESP32 compiler", "ESP32 linker", "board"],
        message,
    );
}

#[test]
fn problems_in_the_project_are_named() {
    let test = Test::new("project");
    let cargo = |says: &str| test.run("device", &[], &[("FAKE_CARGO", says)]);
    let output = cargo(
        "error: failed to get `auris-os` as a dependency of package `device`\n\nCaused by:\n  unable to update https://me:secret@host/auris?tag=v0.1.0\n\nCaused by:\n  failed to authenticate\n",
    );
    let message = "Cargo cannot get Auris: unable to update https://***@host/auris?tag=v0.1.0: failed to authenticate. Check the auris line in Cargo.toml, your network, and that you may read the repository";
    let (source, release) = (["Auris source"], ["Auris release"]);
    assert_fails(&output, 1, &source, &release, message);
    let output = cargo("error: unclosed table\n --> Cargo.toml:1:6\n");
    let message = "Cargo cannot read the project: unclosed table: Cargo.toml:1:6";
    assert_fails(&output, 1, &source, &release, message);

    test.metadata("/", "null");
    let output = test.run("device", &[], &[]);
    let message = "this command was built from another folder";
    assert_fails(&output, 1, &release, &[], message);
    test.metadata("/", r#""git+https://me:secret@host/auris?tag=v0.0.9#12""#);
    let output = test.run("device", &[], &[]);
    let message = "the project uses Auris 0.0.9, but this command is from";
    assert_fails(&output, 1, &release, &[], message);

    let test = Test::new("project");
    write(&test.folder.join("device/auris.toml"), "schema = 2\n");
    let output = test.run("device", &[&test.port()], &[]);
    let message = "auris.toml:1: this file has schema = 2, but this version of Auris knows only 1";
    assert_fails(&output, 1, &["project settings"], &["board"], message);
    assert_eq!(test.contacts(), 0);
}

#[test]
fn a_board_is_checked_only_with_port() {
    let test = Test::new("board");
    let port = test.port();
    for folder in ["", "device"] {
        let output = test.run(folder, &[&port], &[]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("3.1, and esp32-wroom-32 needs 3.0 or newer"));
        assert!(text.contains("4MB, and esp32-wroom-32 needs 4MB"));
        assert!(!text.contains("00:11"), "{text}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("port. This restarts it\n"), "{error}");
    }
    let log = fs::read_to_string(test.folder.join("log")).unwrap();
    assert!(log.starts_with("board-info ") && log.contains(" --after hard-reset "));

    for (change, code, failed, message) in [
        (
            ("FAKE_REVISION", "1.0"),
            1,
            "chip revision",
            "the chip has revision 1.0, but esp32-wroom-32 needs 3.0 or newer",
        ),
        (
            ("FAKE_SIZE", "2MB"),
            1,
            "flash size",
            "the board has 2MB of flash, but esp32-wroom-32 needs 4MB",
        ),
        (
            ("FAKE_ERROR", "Error while connecting to device"),
            3,
            "board",
            "does not answer: Error while connecting to device. Check the cable",
        ),
        (
            (
                "FAKE_ERROR",
                "Chip provided (esp32) does not match the detected chip (esp32c3)",
            ),
            1,
            "board",
            "is not an ESP32",
        ),
    ] {
        let output = test.run("", &[&port], &[change]);
        assert_fails(&output, code, &[failed], &[], message);
    }

    let count = test.contacts();
    let output = test.run("", &["--port", "/no/such/port"], &[]);
    assert_fails(
        &output,
        3,
        &["board"],
        &[],
        "there is no port /no/such/port",
    );
    let _open = fs::File::open(test.folder.join("port")).unwrap();
    let path = format!("{}/bin:/usr/sbin:/usr/bin", test.folder.display());
    let output = test.run("", &[&port], &[("PATH", &path)]);
    assert_fails(
        &output,
        1,
        &["board"],
        &[],
        "Close that program and try again",
    );
    assert_eq!(test.contacts(), count);
}

#[test]
fn json_and_wrong_usage() {
    let test = Test::new("json");
    let json = |output: &Output, code: i32| -> Value {
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let good = json(&test.run("device", &["--json"], &[]), 0);
    assert_eq!(good["ok"], true);
    assert_eq!(good["checks"].as_array().unwrap().len(), 10);
    assert!(good["adapters"].is_array());
    let bad = json(&test.run("", &["--json"], &[("FAKE_VERSION", "4.6.0")]), 1);
    assert_eq!((&bad["ok"], &bad["exit_code"]), (&false.into(), &1.into()));
    assert_eq!(bad["error"], "problems found with: espflash");
    let espflash = &bad["checks"][4];
    assert_eq!(espflash["name"], "espflash");
    assert_eq!(espflash["state"], "failed");
    assert!(espflash["message"].as_str().unwrap().contains("4.6.0"));
    let args = ["--json", "--port", "/no/such/port"];
    assert_eq!(json(&test.run("", &args, &[]), 3)["exit_code"], 3);

    let output = test.run("", &["--fix"], &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("`doctor` does not take --fix"));
}
