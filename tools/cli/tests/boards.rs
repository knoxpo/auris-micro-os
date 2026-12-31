//! The commands about board files, and `auris explain` for the codes of their checks. None of them
//! may need a compiler, so there is none in PATH. scripts/project_test.sh runs those that build.
#![cfg(unix)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};

use serde_json::Value;

const SETTINGS: &str = "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n";
const BOARD: &str = "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n";
const BENCH: &str = include_str!("../../../examples/esp32/bench/boards/bench.toml");

fn project(test: &str, board: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("boards-{test}"));
    let _ = fs::remove_dir_all(&folder);
    for part in ["boards", "src"] {
        fs::create_dir_all(folder.join(part)).unwrap();
    }
    fs::write(folder.join("auris.toml"), SETTINGS).unwrap();
    fs::write(folder.join("boards/device.toml"), board).unwrap();
    folder
}

fn light(pin: u8) -> String {
    format!("{BOARD}[devices.a]\ndriver = \"auris-gpio-led\"\nbind = {{ output = {pin} }}\n")
}

fn auris(folder: &Path, words: &str) -> Output {
    let mut command = common::auris(folder);
    command.env("PATH", folder.join("no-programs"));
    command.args(words.split_whitespace()).output().unwrap()
}

#[track_caller]
fn passes(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[track_caller]
fn fails(output: &Output, code: i32, message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(message), "{message:?} is not in {text:?}");
}

fn json(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn board_check_says_what_is_wrong_and_where() {
    let folder = project("check", BENCH);
    let text = passes(&auris(&folder.join("src"), "board check"));
    assert!(
        text.starts_with("Checked boards/device.toml, no problems\n"),
        "{text}"
    );
    assert!(text.contains("  buses     i2c0\n"), "{text}");

    // A warning is no failure.
    let folder = project("check", &light(12));
    let output = auris(&folder, "board check");
    assert!(passes(&output).contains("warnings  1"));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.starts_with("warning: boards/device.toml:7: HW-101: "));
    let result = json(&auris(&folder, "board check --json"));
    assert_eq!(result["devices"][0], "a");
    assert_eq!(result["warnings"][0]["code"], "HW-101");

    // The same with the line ends of Windows.
    for board in [light(34), light(34).replace('\n', "\r\n")] {
        let folder = project("check", &board);
        let output = auris(&folder, "board check");
        fails(
            &output,
            1,
            "error: boards/device.toml:7: HW-001: output of a",
        );
        let output = auris(&folder, "board check --json");
        assert_eq!(output.status.code(), Some(1));
        let result = json(&output);
        assert_eq!(result["ok"], false);
        assert_eq!(result["problems"][0]["line"], 7);
        assert_eq!(result["problems"][0]["code"], "HW-001");
    }
    fs::write(folder.join("auris.toml"), SETTINGS.replace("micro", "edge")).unwrap();
    let message = "auris.toml:3: the profile edge is planned";
    fails(&auris(&folder, "board check"), 1, message);
}

#[test]
fn board_check_takes_one_file_from_anywhere() {
    let calibrated = "[devices.level]\ndriver = \"auris-adc-voltage\"\nbind = { input = 34 }\ncalibration = \"boards/calibration.toml\"\n";
    let folder = project("one", &light(34));
    let calibration = include_str!("../../../examples/esp32/board-test/boards/calibration.toml");
    fs::write(folder.join("boards/calibration.toml"), calibration).unwrap();
    let other = format!("{BOARD}{calibrated}");
    fs::write(folder.join("boards/other.toml"), other).unwrap();
    // The file is found from here, and the calibration from the folder of the project.
    for (from, file) in [("", "boards/other.toml"), ("boards", "other.toml")] {
        let text = passes(&auris(&folder.join(from), &format!("board check {file}")));
        assert!(text.contains("devices   level"), "{text}");
    }
    let output = auris(&folder, "board check boards/none.toml");
    fails(&output, 1, "boards/none.toml: cannot read this file");
    // Outside a project.
    fs::remove_file(folder.join("auris.toml")).unwrap();
    passes(&auris(&folder, "board check boards/other.toml"));
    let output = auris(&folder, "board check boards/device.toml");
    fails(&output, 1, "boards/device.toml:7: HW-001");
    fails(
        &auris(&folder, "board check"),
        2,
        "there is no auris.toml in",
    );
}

#[test]
fn board_init_starts_a_file_and_replaces_none() {
    let folder = project("init", BOARD);
    let output = auris(
        &folder.join("src"),
        "board init two --target esp32-wroom-32",
    );
    let text = passes(&output);
    assert!(text.starts_with("Created boards/two.toml\n  target  esp32-wroom-32\nNext: "));
    passes(&auris(&folder, "board check boards/two.toml"));
    let result = json(&auris(
        &folder,
        "board init three --board=esp32-devkit-v1 --json",
    ));
    assert_eq!(result["board"], "boards/three.toml");
    let three = fs::read_to_string(folder.join("boards/three.toml")).unwrap();
    let ours = include_str!("../../../boards/esp32-devkit-v1/board.toml");
    assert_eq!(three, ours);

    for (words, message) in [
        ("", "the name is missing"),
        ("four", "--target is missing"),
        (
            "two --target esp32-wroom-32",
            "boards/two.toml exists already",
        ),
        ("Two --target esp32-wroom-32", "cannot be a board name"),
        ("con --target esp32-wroom-32", "because Windows uses it"),
        ("../x --target esp32-wroom-32", "cannot be a board name"),
        ("four --target esp8266", "there is no target esp8266"),
        (
            "four --board esp32-devkit-v2",
            "Did you mean esp32-devkit-v1?",
        ),
    ] {
        fails(&auris(&folder, &format!("board init {words}")), 2, message);
    }
    assert_eq!(fs::read_dir(folder.join("boards")).unwrap().count(), 3);
    let settings = fs::read_to_string(folder.join("auris.toml")).unwrap();
    assert_eq!(settings, SETTINGS);
    // Without the folder for board files, and outside a project.
    fs::remove_dir_all(folder.join("boards")).unwrap();
    passes(&auris(&folder, "board init two --target esp32-wroom-32"));
    fs::remove_file(folder.join("auris.toml")).unwrap();
    let output = auris(&folder, "board init four --target esp32-wroom-32");
    fails(&output, 2, "there is no auris.toml in");
}

#[test]
fn inspect_pins_shows_every_pin() {
    let folder = project("pins", BENCH);
    let text = passes(&auris(&folder, "inspect pins"));
    for line in [
        "  21  i2c0 (sda)",
        "  22  i2c0 (scl)",
        "  19  pump (output)",
        "   6  flash",
        "   1  serial console",
        "  25  free",
        "On i2c0 at 100000 Hz: liquid_sensor",
    ] {
        assert!(text.lines().any(|l| l == line), "{line:?} is not in {text}");
    }
    let result = json(&auris(&folder, "inspect pins --json"));
    let pins = result["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 32);
    let pin = |number: u8| pins.iter().find(|p| p["gpio"] == number).unwrap();
    let seen = |number| {
        let pin = pin(number);
        ["state", "used_by", "binding", "adc", "input_only"].map(|key| pin[key].to_string())
    };
    let battery = [r#""used""#, r#""battery""#, r#""input""#, "1", "true"];
    assert_eq!(seen(34), battery);
    assert_eq!(seen(25), [r#""free""#, "null", "null", "2", "false"]);
    let console = [
        r#""reserved""#,
        r#""serial console""#,
        "null",
        "null",
        "false",
    ];
    assert_eq!(seen(3), console);
    let note = pin(12)["notes"][0].as_str().unwrap();
    assert!(note.contains("this module does not start"), "{note}");

    let notes = pin(36)["notes"].as_array().unwrap();
    assert!(
        notes
            .iter()
            .any(|n| n == "sees a short false pulse when the ADC powers up")
    );

    let folder = project("pins", &light(12));
    let output = auris(&folder, "inspect pins");
    passes(&output);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.starts_with("warning: boards/device.toml:7: HW-101: "));
    let folder = project("pins", &light(34));
    fails(&auris(&folder, "inspect pins"), 1, "HW-001");

    // A serial line has no entry under [devices], so nothing is said about devices.
    let uart = "[buses.uart1]\ntype = \"uart\"\nbind = { rx = 16 }\nbaud = 9600\n";
    let folder = project("pins", &format!("{BOARD}{uart}"));
    let text = passes(&auris(&folder, "inspect pins"));
    assert!(text.ends_with("\n\nuart1 at 9600 baud\n"), "{text}");
}

#[test]
fn explain_knows_the_codes_without_a_project() {
    let folder = project("explain", BOARD);
    let outside = Path::new("/");
    let text = passes(&auris(outside, "explain hw-004"));
    assert!(text.starts_with("HW-004: Two devices"), "{text}");
    let result = json(&auris(outside, "explain HW-101 --json"));
    assert_eq!(result["found"][0]["kind"], "check");
    fails(
        &auris(outside, "explain HW-999"),
        2,
        "The codes are: HW-001",
    );
    fails(&auris(outside, "explain"), 2, "what to explain is missing");
    fails(&auris(outside, "explain éé"), 2, "there is no auris.toml");
    // Everything else needs a build.
    for words in ["explain auris", "inspect memory"] {
        fails(&auris(&folder, words), 1, "rustup is not installed");
    }
}

#[test]
fn a_command_with_two_words_says_which_ones() {
    let folder = project("words", BOARD);
    let message = "`inspect` needs one more word. Use `auris inspect pins` or `auris inspect memory` or `auris inspect crashes` or `auris inspect tasks` or `auris inspect power`";
    fails(&auris(&folder, "inspect"), 2, message);
    let message = "there is no command inspect radio.";
    fails(&auris(&folder, "inspect radio"), 2, message);
    fails(&auris(&folder, "bord check"), 2, "Did you mean board?");
    for words in ["help board", "board --help"] {
        assert!(passes(&auris(&folder, words)).contains("  board check  "));
    }
    let help = passes(&auris(&folder, "help board init"));
    assert!(help.contains("usage: auris board init <name> [options]"));
    assert_eq!(passes(&auris(&folder, "board init --help")), help);
}
