//! `auris setup` with stand-ins for rustup, espup and curl, so that nothing is installed. The
//! downloads themselves are tested in src/setup.rs.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use common::{DOWN, ENTER, ESC, Terminal, auris};
use serde_json::Value;

/// Knows a toolchain when its file is there.
const RUSTUP: &str = r#"case "$*" in
  --version) echo 'rustup 1.29.4 (2026-11-02)' ;;
  "toolchain list") if [ -e "$HERE/esp" ]; then echo esp; fi ;;
  "toolchain install 1.100.1 --no-self-update --profile minimal") echo 'rustc 1.100.1 (0)' >"$HERE/rust" ;;
  "run 1.100.1 rustc --version") read -r line <"$HERE/rust" && echo "$line" ;;
  "run esp rustc --version") read -r line <"$HERE/esp" && echo "$line" ;;
  "run esp rustc --print=sysroot") echo "$HERE/sysroot" ;;
  *) echo "unexpected: $*" >&2; exit 1 ;;
esac"#;
const ESPUP: &str = r#"if [ "$1" = --version ]; then echo 'espup 0.19.0'; exit; fi
echo "$*" >>"$HERE/espup.log"
echo 'text on the normal output'
[ ! -e "$HERE/broken" ] || exit 1
echo 'rustc 1.100.0-nightly (0) (1.100.0.0)' >"$HERE/esp""#;
const CURL: &str = r#"echo "$*" >>"$HERE/curl.log"
while [ "$1" != --output ]; do shift; done
echo 'another file' >"$2""#;
const LINKER: &str = "sysroot/xtensa-esp-elf/1/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc";

struct Test {
    folder: PathBuf,
}

impl Test {
    /// With a rustup that has no toolchain, and with espup and espflash.
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("setup-{name}"));
        let _ = fs::remove_dir_all(&folder);
        let test = Self { folder };
        test.program("bin/rustup", RUSTUP);
        test.program("bin/curl", CURL);
        test.program("bin/espflash", "echo 'espflash 4.7.0'");
        for name in ["cc", "tar", "unzip"] {
            test.program(&format!("bin/{name}"), "");
        }
        test.program("home/tools/espup-0.19.0/espup", ESPUP);
        test.program(LINKER, "");
        test
    }

    fn program(&self, file: &str, text: &str) {
        let file = self.folder.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let here = self.folder.display();
        fs::write(&file, format!("#!/bin/sh\nHERE='{here}'\n{text}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = auris(&self.folder);
        command.env("PATH", self.folder.join("bin"));
        command.env("AURIS_HOME", self.folder.join("home"));
        command.arg("setup").args(args);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn has(&self, file: &str) -> bool {
        self.folder.join(file).exists()
    }
}

#[track_caller]
fn assert_ends(output: &Output, code: i32, stdout: &str, stderr: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(stdout), "{stdout:?} is not in {text}");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(stderr), "{stderr:?} is not in {text}");
}

#[test]
fn nothing_happens_without_a_yes() {
    let test = Test::new("plan");
    fs::remove_file(test.folder.join("bin/rustup")).unwrap();
    fs::remove_dir_all(test.folder.join("home")).unwrap();
    let size = "About 402 MB to download";
    assert_ends(&test.run(&[]), 2, size, "Add --yes to install this");
    assert_ends(&test.run(&["--no-input"]), 2, size, "Add --yes");
    let output = test.run(&["--dry-run", "--yes"]);
    assert_ends(&output, 0, "Nothing was installed", "");
    let text = String::from_utf8(output.stdout).unwrap();
    for part in [
        "rustup 1.29.4              will be installed, 11 MB\n    from https://static.rust-lang.org/",
        "Rust 1.100.1",
        "espup 0.19.0",
        "ESP32 compiler 1.100.0.0   will be installed, 289 MB",
        "espflash 4.7.0             already there",
        "espup downloads the compiler. It trusts the address (HTTPS) and compares no checksum",
    ] {
        assert!(text.contains(part), "{part:?} is not in {text}");
    }
    assert!(!text.contains("replaces the toolchain"), "{text}");

    let output = test.run(&["--json"]);
    assert_ends(&output, 2, "", "");
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["ok"], false);
    assert_eq!(json["parts"][0]["name"], "rustup");
    assert_eq!(json["parts"][0]["there"], false);
    assert!(!test.has("home") && !test.has("curl.log"));
}

#[test]
fn it_installs_what_is_missing_and_then_nothing() {
    let test = Test::new("yes");
    let output = test.run(&["--yes"]);
    assert_ends(
        &output,
        0,
        "Everything is installed. Next: auris new",
        "text on the normal",
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("ok       ESP32 compiler    1.100.0.0\n"),
        "{text}"
    );
    let export = test.folder.join("home/export-esp.sh");
    assert_eq!(
        fs::read_to_string(test.folder.join("espup.log")).unwrap(),
        format!(
            "install --targets esp32 --name esp --toolchain-version 1.100.0.0 --stable-version 1.100.1 --export-file {}\n",
            export.display()
        )
    );
    for args in [&["--yes"][..], &[]] {
        assert_ends(&test.run(args), 0, "Everything is there already", "");
    }
    assert!(!test.has("curl.log"), "espup was there already");

    // Another version gets replaced, and says so.
    fs::write(test.folder.join("esp"), "rustc 1.99.0 (1.99.0.0)\n").unwrap();
    let text = "This replaces the toolchain `esp` that is there";
    assert_ends(&test.run(&["--dry-run"]), 0, text, "");
    let output = test.run(&["--yes", "--json"]);
    assert_ends(&output, 0, "", "text on the normal output");
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["ok"], true);
}

#[test]
fn a_problem_stops_it() {
    let test = Test::new("problem");
    fs::write(test.folder.join("broken"), "").unwrap();
    let output = test.run(&["--yes"]);
    assert_ends(
        &output,
        1,
        "",
        "espup failed. Its message is above. If that is about a rate limit",
    );
    assert_ends(
        &output,
        1,
        "",
        "set GITHUB_TOKEN. Run `auris setup` again to go on",
    );
    fs::remove_file(test.folder.join("broken")).unwrap();

    // Not the file that the checksum belongs to.
    fs::remove_dir_all(test.folder.join("home")).unwrap();
    assert_ends(
        &test.run(&["--yes"]),
        1,
        "",
        "is not the expected file, so it was deleted",
    );
    let log = fs::read_to_string(test.folder.join("curl.log")).unwrap();
    assert!(log.contains("--proto =https "), "{log}");
    assert_eq!(
        fs::read_dir(test.folder.join("home/tools"))
            .unwrap()
            .count(),
        0
    );

    // Without curl, nothing starts.
    fs::remove_file(test.folder.join("bin/curl")).unwrap();
    assert_ends(&test.run(&["--yes"]), 1, "by hand first", "curl is missing");
    assert_ends(&test.run(&["--dry-run"]), 0, "", "curl is missing");
}

/// The plan is in the file, so whoever sits at the terminal cannot know what a yes would mean.
#[test]
fn it_does_not_ask_when_its_plan_goes_to_a_file() {
    let test = Test::new("file");
    let setup = test.command(&[]);
    let mut shell = Command::new("/bin/sh");
    shell.envs(setup.get_envs().filter_map(|(k, v)| Some((k, v?))));
    shell.args(["-c", "\"$0\" setup >plan"]);
    shell.arg(setup.get_program()).current_dir(&test.folder);
    let mut setup = Terminal::start(shell, 40, 100);
    assert_eq!(setup.end(), Some(2), "{}", setup.screen.text());
    assert!(setup.screen.text().contains("Add --yes to install this"));
    let plan = fs::read_to_string(test.folder.join("plan")).unwrap();
    assert!(plan.contains("will be installed"), "{plan}");
    assert!(!test.has("espup.log"));
}

#[test]
fn it_asks_once_in_a_terminal() {
    let test = Test::new("ask");
    for (keys, code, text) in [
        (&[DOWN, ENTER][..], 1, "nothing was installed"),
        (&[ESC], 130, "Cancelled. Nothing was changed"),
        (&[ENTER], 0, "Everything is installed"),
    ] {
        let mut setup = Terminal::start(test.command(&[]), 40, 100);
        setup.wait_for("Install this?");
        assert!(!test.has("espup.log"));
        for key in keys {
            setup.press(key);
        }
        assert_eq!(setup.end(), Some(code), "{}", setup.screen.text());
        assert!(
            setup.screen.text().contains(text),
            "{}",
            setup.screen.text()
        );
    }
}

#[test]
fn espup_in_path_gets_a_folder_for_its_file() {
    let test = Test::new("no-home");
    fs::remove_dir_all(test.folder.join("home")).unwrap();
    // Like the real one, it writes the file last, and does not make the folder.
    let writes = "while [ \"$1\" != --export-file ]; do shift; done\necho export >\"$2\"";
    test.program("bin/espup", &format!("{ESPUP}\n{writes}"));
    let output = test.run(&["--yes"]);
    assert_ends(&output, 0, "Everything is installed", "");
    assert!(test.has("home/export-esp.sh"));
}

#[test]
fn a_broken_espflash_does_not_hide_a_good_one() {
    let test = Test::new("broken-espflash");
    let broken = fs::Permissions::from_mode(0o644);
    fs::set_permissions(test.folder.join("bin/espflash"), broken).unwrap();
    let output = test.run(&["--dry-run"]);
    assert_ends(
        &output,
        0,
        "espflash 4.7.0             will be installed",
        "",
    );
    test.program(
        "home/tools/espflash-4.7.0/espflash",
        "echo 'espflash 4.7.0'",
    );
    let output = test.run(&["--dry-run"]);
    assert_ends(&output, 0, "espflash 4.7.0             already there", "");
}
