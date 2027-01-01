//! Runs the `auris` command as a person or a script would.
#![cfg(unix)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const TARGET: &str = "esp32-wroom-32";

/// An empty folder for one test.
fn empty(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Runs `auris` with these words.
fn auris(folder: &Path, words: &str) -> Output {
    auris_args(folder, &words.split_whitespace().collect::<Vec<_>>())
}

fn auris_args(folder: &Path, args: &[&str]) -> Output {
    common::auris(folder).args(args).output().unwrap()
}

/// With everything right except `words`.
fn new(folder: &Path, words: &str) -> Output {
    let mut args = vec!["new", "--os-path", REPOSITORY];
    args.extend(words.split_whitespace());
    auris_args(folder, &args)
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).unwrap()
}

/// Refused as wrong usage, with this in the message.
fn assert_refused(output: &Output, message: &str) {
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(stdout(output), "");
    let text = stderr(output);
    assert!(text.contains(message), "{message:?} is not in {text:?}");
}

/// All files below a folder, sorted.
fn files(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let path = path.strip_prefix(folder).unwrap();
                found.push(path.to_str().unwrap().to_owned());
            }
        }
    }
    found.sort();
    found
}

fn read(folder: &Path, file: &str) -> String {
    fs::read_to_string(folder.join(file)).unwrap()
}

fn in_repository(file: &str) -> String {
    read(Path::new(REPOSITORY), file)
}

#[test]
fn creates_a_project() {
    let folder = empty("project");
    let output = new(&folder, "device --profile micro --target esp32-wroom-32");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(stdout(&output).starts_with("Created device\n"));
    let project = folder.join("device");
    assert_eq!(
        files(&project),
        [
            ".cargo/config.toml",
            ".gitignore",
            "Cargo.lock",
            "Cargo.toml",
            "auris.toml",
            "boards/device.toml",
            "build.rs",
            "rust-toolchain.toml",
            "src/main.rs",
        ]
    );

    let hello = "examples/esp32/hello";
    for file in ["src/main.rs", "build.rs"] {
        assert_eq!(
            read(&project, file),
            in_repository(&format!("{hello}/{file}"))
        );
    }
    assert_eq!(read(&project, "Cargo.lock"), in_repository("Cargo.lock"));
    assert_eq!(read(&project, ".gitignore"), "/target\n");
    assert_eq!(
        read(&project, "auris.toml"),
        "schema = 1\n\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n"
    );
    let board = read(&project, "boards/device.toml");
    assert!(
        board
            .ends_with("\nschema = 1\n\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n")
    );

    let manifest = read(&project, "Cargo.toml");
    let package = Path::new(REPOSITORY).join("crates/auris");
    let package = package.canonicalize().unwrap();
    let auris = format!(
        "auris = {{ package = \"auris-os\", path = {package:?}, features = [\"esp32\"] }}\n"
    );
    for part in [
        "[package]\nname = \"device\"\nversion = \"0.1.0\"\n",
        "\n[workspace]\n\n",
        "[[bin]]\nname = \"device\"\npath = \"src/main.rs\"\ntest = false\nbench = false\n",
        &auris,
    ] {
        assert!(manifest.contains(part), "{part:?} is not in {manifest}");
    }
    assert_eq!(manifest.matches("trim-paths = \"all\"").count(), 2);
    assert!(read(&project, ".cargo/config.toml").contains("trim-paths = true"));
    for text in [&manifest, &board] {
        assert!(!text.contains("esp-hal") && !text.contains("{name}"));
    }
}

#[test]
fn lite_writes_its_size() {
    let folder = empty("lite");
    for (name, option, size) in [
        ("one", "", "1MB"),
        ("two", "--flash-size 1MB", "1MB"),
        ("three", "--flash-size=512KB", "512KB"),
    ] {
        let output = new(
            &folder,
            &format!("{name} --profile lite {option} --target {TARGET}"),
        );
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let text = stdout(&output);
        assert!(
            text.contains(&format!("profile  lite with {size} of flash\n")),
            "{text}"
        );
        assert_eq!(
            read(&folder.join(name), "auris.toml"),
            format!(
                "schema = 1\n\n[app]\nprofile = \"lite\"\nflash_size = \"{size}\"\nboard = \"boards/{name}.toml\"\n"
            )
        );
    }
}

/// One size, so there is nothing to choose and nothing to write down.
#[test]
fn nano_needs_no_size() {
    let folder = empty("nano");
    for (name, option) in [("one", ""), ("two", "--flash-size 256KB")] {
        let output = new(
            &folder,
            &format!("{name} --profile nano {option} --target {TARGET}"),
        );
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(stdout(&output).contains("profile  nano\n"));
        assert_eq!(
            read(&folder.join(name), "auris.toml"),
            format!("schema = 1\n\n[app]\nprofile = \"nano\"\nboard = \"boards/{name}.toml\"\n")
        );
    }
}

#[test]
fn a_board_selects_its_target() {
    let folder = empty("board");
    for (name, target) in [("one", ""), ("two", "--target esp32-wroom-32")] {
        let words = format!("{name} --profile=micro --board=esp32-devkit-v1 {target}");
        let output = new(&folder, &words);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(stdout(&output).contains(TARGET));
        let project = folder.join(name);
        let file = "boards/esp32-devkit-v1.toml";
        assert!(read(&project, "auris.toml").contains(file));
        assert_eq!(
            read(&project, file),
            in_repository("boards/esp32-devkit-v1/board.toml")
        );
    }
}

#[test]
fn without_a_profile_it_lists_all_five() {
    let folder = empty("list");
    let output = new(&folder, "device --target esp32-wroom-32");
    assert_refused(&output, "--profile is missing");
    for line in [
        "nano        256 KiB\n",
        "lite        512 KiB-1 MiB\n",
        "micro       2 MiB\n",
        "micro-plus  4-16 MiB        planned",
        "edge        32 MiB or more  planned",
    ] {
        assert!(stderr(&output).contains(line), "{}", stderr(&output));
    }
    assert!(files(&folder).is_empty());
}

#[test]
fn wrong_usage_is_refused_and_leaves_nothing() {
    let folder = empty("refused");
    let good = "--profile micro --target esp32-wroom-32";
    for profile in ["micro-plus", "edge"] {
        let output = new(
            &folder,
            &format!("device --profile {profile} --target {TARGET}"),
        );
        assert_refused(&output, &format!("{profile} is planned"));
    }
    for (words, message) in [
        (
            "auris --profile micro --target esp32-wroom-32",
            "because the system itself has it",
        ),
        (
            "device --profile Micro --target esp32-wroom-32",
            "no profile Micro",
        ),
        (
            "device --profile micro",
            "--target is missing. The targets are: esp32-wroom-32",
        ),
        (
            "device --profile micro --target esp8266",
            "The targets are: esp32-wroom-32",
        ),
        (
            "device --profile micro --target esp32-devkit-v1",
            "is a board, not a target. Use --board esp32-devkit-v1",
        ),
        // Also when the board is named right beside it.
        (
            "device --profile micro --target esp32-devkit-v1 --board esp32-devkit-v1",
            "is a board, not a target",
        ),
        (
            "device --profile micro --board nodemcu",
            "The boards are: esp32-devkit-v1",
        ),
        (
            "device --profile micro --board esp32-wroom-32",
            "is a target, not a board. Use --target esp32-wroom-32",
        ),
        (
            "--profile micro --target esp32-wroom-32",
            "the name is missing",
        ),
        ("device --target --profile micro", "--target needs a value"),
        ("device --profile micro --target", "--target needs a value"),
        ("device --profile micro --target=", "--target needs a value"),
        (
            "device --profile micro --profile micro",
            "--profile is there twice",
        ),
        (
            "device --profile lite --flash-size 2MB --target esp32-wroom-32",
            "the profile lite takes 1MB or 512KB of flash, not 2MB",
        ),
        (
            "device --profile micro --flash-size 1MB --target esp32-wroom-32",
            "the profile micro takes 2MB of flash, not 1MB",
        ),
        (
            "device --profile nano --flash-size 32KB --target esp32-wroom-32",
            "the profile nano takes 256KB of flash, not 32KB",
        ),
        (
            "device --profile lite --flash-size",
            "--flash-size needs a value",
        ),
        ("device --colour red", "`new` does not take --colour"),
        ("device pump --profile micro", "takes one name"),
    ] {
        assert_refused(&new(&folder, words), message);
    }
    for name in [
        "9lives",
        "Pump",
        "a.b",
        "../device",
        "/device",
        "ünï",
        "_",
        "a\"b",
        "test",
        "core",
        "proc-macro",
        "nul",
        "self",
        "build",
        "deps",
        "compiler_builtins",
    ] {
        assert_refused(&new(&folder, &format!("{name} {good}")), "project name");
    }
    assert_refused(&auris_args(&folder, &["new", ""]), "project name");
    assert_refused(&auris(&folder, ""), "a command is missing");
    assert_refused(
        &auris(&folder, "update"),
        "no command update. The commands are new, ",
    );
    let hint = "no command biuld. Did you mean build? The commands are";
    assert_refused(&auris(&folder, "biuld"), hint);
    for (words, hint) in [
        (
            "--profile micr --target esp32-wroom-32",
            "Did you mean micro?",
        ),
        (
            "--profile micro --target esp32-wrom-32",
            "Did you mean esp32-wroom-32?",
        ),
        (
            "--profile micro --board esp32-devkit-1",
            "Did you mean esp32-devkit-v1?",
        ),
        (
            "--profil micro",
            "does not take --profil. Did you mean --profile?",
        ),
    ] {
        assert_refused(&new(&folder, &format!("device {words}")), hint);
    }
    assert!(files(&folder).is_empty());
    // Not even an empty folder.
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn only_the_checkout_it_was_built_from_is_accepted() {
    let folder = empty("os-path");
    let words = format!("new device --profile micro --target {TARGET}");
    assert_refused(
        &auris(&folder, &words),
        "is not a release, so a project needs a local copy",
    );
    for (path, message) in [
        (".", "was built from"),
        ("nowhere", "cannot open --os-path"),
    ] {
        let output = auris(&folder, &format!("{words} --os-path {path}"));
        assert_refused(&output, message);
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn whatever_exists_stays() {
    let folder = empty("existing");
    fs::create_dir(folder.join("folder")).unwrap();
    fs::write(folder.join("file"), "mine").unwrap();
    std::os::unix::fs::symlink("nowhere", folder.join("link")).unwrap();
    for name in ["folder", "file", "link"] {
        let output = new(
            &folder,
            &format!("{name} --profile micro --target {TARGET}"),
        );
        assert_refused(&output, &format!("{name} exists already"));
    }
    assert_eq!(files(&folder), ["file", "link"]);
    assert_eq!(read(&folder, "file"), "mine");
}

#[test]
fn a_folder_that_cannot_be_written_is_a_failure() {
    use std::os::unix::fs::PermissionsExt;
    let folder = empty("read-only");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let output = new(
        &folder,
        &format!("device --profile micro --target {TARGET}"),
    );
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(stderr(&output).contains("cannot create device"));
}

#[test]
fn json() {
    let folder = empty("json");
    let output = new(
        &folder,
        &format!("device --profile micro --target {TARGET} --json"),
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        stdout(&output),
        concat!(
            r#"{"ok":true,"name":"device","profile":"micro","flash_size":"2MB","target":"esp32-wroom-32","#,
            r#""board":"boards/device.toml","files":["Cargo.toml","Cargo.lock","auris.toml","#,
            r#""boards/device.toml","build.rs",".cargo/config.toml","rust-toolchain.toml","#,
            r#""src/main.rs",".gitignore"]}"#,
            "\n"
        )
    );

    let output = new(&folder, "pump --json");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(
        stdout(&output),
        concat!(
            r#"{"ok":false,"exit_code":2,"error":"--profile is missing. Use --profile nano, --profile lite or --profile micro","#,
            r#""profiles":[{"id":"nano","flash":"256 KiB","flash_sizes":["256KB"],"available":true},"#,
            r#"{"id":"lite","flash":"512 KiB-1 MiB","flash_sizes":["1MB","512KB"],"available":true},"#,
            r#"{"id":"micro","flash":"2 MiB","flash_sizes":["2MB"],"available":true},"#,
            r#"{"id":"micro-plus","flash":"4-16 MiB","flash_sizes":[],"available":false},"#,
            r#"{"id":"edge","flash":"32 MiB or more","flash_sizes":[],"available":false}]}"#,
            "\n"
        )
    );
    // Wrong usage of the options is JSON too.
    let output = new(&folder, "pump --colour --json");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(stdout(&output).starts_with(r#"{"ok":false,"exit_code":2,"error":""#));
    assert_eq!(stderr(&output), "");
    assert!(!folder.join("pump").exists());
}

#[test]
fn help_and_version_need_nothing() {
    let folder = empty("help");
    let shown = |words: &str| {
        let output = auris(&folder, words);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(stderr(&output), "");
        stdout(&output).to_owned()
    };
    let all = shown("--help");
    assert!(all.contains("usage: auris <command>"), "{all}");
    assert_eq!(shown("help"), all);
    assert_eq!(shown("-h"), all);
    let flash = shown("flash --help");
    assert!(flash.contains("--dry-run") && flash.contains("example: auris flash"));
    assert_eq!(shown("help flash"), flash);
    assert_eq!(shown("flash --port x -h"), flash);
    assert_refused(&auris(&folder, "help flahs"), "Did you mean flash?");

    let number = env!("CARGO_PKG_VERSION");
    let version = format!("auris {number} (built from source, not a release)\n");
    assert_eq!(shown("--version"), version);
    assert_eq!(shown("-V"), version);
    let json = format!(r#"{{"ok":true,"version":"{number}","release":false}}"#);
    assert_eq!(shown("--version --json"), json + "\n");
}

#[test]
fn json_works_in_any_place() {
    let folder = empty("json-place");
    let output = auris(&folder, "--json new");
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(stdout(&output).contains("the name is missing"));
    let args = ["--json", "new", "device", "--profile", "micro"];
    let rest = ["--target", TARGET, "--os-path", REPOSITORY];
    let output = auris_args(&folder, &[&args[..], &rest].concat());
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(stdout(&output).starts_with(r#"{"ok":true,"#));
}

#[test]
fn output_that_nobody_reads_changes_nothing() {
    let folder = empty("closed-output");
    for (target, code) in [(TARGET, 0), ("esp8266", 2)] {
        let (stdout_reader, stdout) = std::io::pipe().unwrap();
        let (stderr_reader, stderr) = std::io::pipe().unwrap();
        drop((stdout_reader, stderr_reader));
        let status = common::auris(&folder)
            .args(["new", "device", "--profile", "micro", "--target", target])
            .args(["--os-path", REPOSITORY])
            .stdout(stdout)
            .stderr(stderr)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(code), "{target}");
    }
    assert!(folder.join("device/src/main.rs").exists());
}
