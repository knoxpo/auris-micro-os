//! What `auris flash` does with the board. It gets stand-ins for the compiler and for
//! espflash, so these tests need neither the ESP32 toolchain nor a board.
//! scripts/project_test.sh writes a real build to a stand-in.
#![cfg(unix)]

mod common;

use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::Duration,
};

use auris_pack::{
    FlashLayout,
    layout::{ALL, LITE_1M, LITE_512K, MICRO, NANO},
    signing::Key,
};

/// Knows one project and compiles nothing.
const RUSTUP: &str = r#"case "$*" in
  "run esp rustc --version") echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.0)' ;;
  "run esp rustc --print=sysroot") echo "$HERE/sysroot" ;;
  "run esp cargo metadata "*) /bin/cat "$HERE/metadata.json" ;;
  *) echo "it does not compile" >&2; exit 1 ;;
esac"#;

/// Notes every write and keeps what it wrote. OUTCOMES says which ones fail. What it reads is the start
/// of the bootloader on the board, in the file `on-board`.
const ESPFLASH: &str = r#"if [ "$1" = --version ]; then echo "espflash ${FAKE_VERSION:-4.7.0}"; exit; fi
if [ "$1" = read-flash ]; then
  case "$*" in *" 0x1000 0x1000 "*) ;; *) echo "it reads something else: $*" >&2; exit 1 ;; esac
  for file; do :; done
  /bin/cp "$HERE/on-board" "$file"; exit
fi
echo "$@" >>"$HERE/log"
count=$(/usr/bin/wc -l <"$HERE/log")
for file; do :; done
/bin/cp "$file" "$HERE/written-$((count))"
outcome=$(echo "$OUTCOMES" | /usr/bin/cut -d' ' -f$((count)))
case "$outcome" in
  slow) /bin/sleep 1 ;;
  lost) printf 'Error:   \303\227 Communication error\n' >&2; exit 1 ;;
  busy) printf 'Error:   \303\227 Failed to open serial port\n  \342\225\260\342\224\200\342\226\266 Device or resource busy\n' >&2; exit 1 ;;
  other-chip) printf 'Error: espflash::chip_mismatch\n\n  \303\227 Chip provided with `-c/--chip` (esp32) does not match the detected chip\n  \342\224\202 (esp32c3)\n  help: x\n' >&2; exit 1 ;;
esac"#;

struct Test {
    folder: PathBuf,
    flash: Vec<u8>,
}

/// One segment of 8 bytes for data RAM, which the bootloader accepts.
fn program() -> Vec<u8> {
    let mut bytes = vec![0; 24];
    bytes[..2].copy_from_slice(&[0xE9, 1]);
    bytes[4..8].copy_from_slice(&0x4008_0000u32.to_le_bytes());
    bytes.extend(0x3FFB_0000u32.to_le_bytes());
    bytes.extend(8u32.to_le_bytes());
    bytes.extend([7; 8]);
    bytes
}

impl Test {
    /// A project with a finished build, and an ordinary file as port.
    fn new(name: &str) -> Self {
        Self::with(name, &MICRO)
    }

    fn with(name: &str, layout: &FlashLayout) -> Self {
        // As in auris.toml, and as in flash.json.
        let (settings, profile) = match layout.name {
            "lite-1m" => ("lite\"\nflash_size = \"1MB", "lite with 1MB of flash"),
            "lite-512k" => ("lite\"\nflash_size = \"512KB", "lite with 512KB of flash"),
            "nano" => ("nano", "nano"),
            _ => ("micro", "micro"),
        };
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("flash-{name}"));
        let _ = fs::remove_dir_all(&folder);
        let linker = "sysroot/xtensa-esp-elf/1/xtensa-esp-elf/bin";
        for part in ["boards", "bin", "target/auris", linker] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let test = Self {
            flash: {
                let record = auris_pack::record(layout, "app", program(), "0.1.0").unwrap();
                auris_pack::flash_image(layout, &[1; 64], &program(), &record).unwrap()
            },
            folder,
        };
        let system = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let system = system.canonicalize().unwrap();
        let system = system.display();
        common::program(
            &test.folder.join(linker).join("xtensa-esp32-elf-gcc"),
            common::GCC,
        );
        test.write("port", "");
        test.write("on-board", "");
        test.write(
            "auris.toml",
            &format!(
                "schema = 1\n[app]\nprofile = \"{settings}\"\nboard = \"boards/device.toml\"\n"
            ),
        );
        test.write(
            "boards/device.toml",
            "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n",
        );
        test.write("metadata.json", &format!(
            r#"{{"packages":[{{"id":"device","name":"device","version":"0.1.0","targets":[{{"kind":["bin"],"name":"device"}}]}},{{"id":"auris","name":"auris-os","version":"0.0.0","source":null,"manifest_path":"{system}/crates/auris/Cargo.toml"}}],"resolve":{{"root":"device","nodes":[]}},"target_directory":"{}/target"}}"#,
            test.folder.display()
        ));
        test.write("target/auris/flash.json", &format!(
            r#"{{"name":"device","version":"0.1.0","profile":"{profile}","target":"esp32-wroom-32","auris":"{system}","crc32":{}}}"#,
            auris_boot::crc32(&test.flash)
        ));
        fs::write(test.folder.join("target/auris/flash.bin"), &test.flash).unwrap();
        for (name, text) in [("rustup", RUSTUP), ("espflash", ESPFLASH)] {
            let file = format!("bin/{name}");
            let here = test.folder.display();
            test.write(&file, &format!("#!/bin/sh\nHERE='{here}'\n{text}\n"));
            let mode = fs::Permissions::from_mode(0o755);
            fs::set_permissions(test.folder.join(file), mode).unwrap();
        }
        test
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.folder.join(file), text).unwrap();
    }

    /// `flash` with these arguments. Never finds a real board: the port is always given.
    fn command(&self, args: &[&str]) -> Command {
        let mut command = common::auris(&self.folder);
        command.env("PATH", self.folder.join("bin"));
        command.env("AURIS_HOME", self.folder.join("home"));
        command.env("AURIS_PORT", self.folder.join("port"));
        // Another program's variable.
        command.env("PORT", "/no/such/port");
        command.arg("flash").args(args);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// The start, the reset and the port of every write.
    fn writes(&self) -> Vec<(String, String, String)> {
        let log = fs::read_to_string(self.folder.join("log")).unwrap_or_default();
        let after = |line: &str, option: &str| {
            let mut words = line.split(' ').skip_while(|word| *word != option);
            words.nth(1).unwrap().to_owned()
        };
        log.lines()
            .map(|line| {
                assert!(line.starts_with("write-bin "), "{line}");
                let start = line.rsplit(' ').nth(1).unwrap().to_owned();
                (start, after(line, "--after"), after(line, "--port"))
            })
            .collect()
    }

    /// The writes, without the port.
    fn order(&self) -> Vec<String> {
        let writes = self.writes().into_iter();
        writes
            .map(|(at, after, _)| format!("{at} {after}"))
            .collect()
    }
}

#[track_caller]
fn assert_fails(output: &Output, code: i32, message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(message), "{message:?} is not in {text:?}");
}

/// Makes a start key for the project, and puts a build into its place as `auris build` makes it. Gives
/// the start of its bootloader. The rest of that never runs here.
fn signed_build(test: &mut Test, key: &Path, on: bool) -> Vec<u8> {
    let key = Key::read(key).unwrap();
    let mut bootloader = vec![0; 100];
    bootloader[0] = 0xE9;
    let mark = auris_boot::bootloader_mark(1).map(u32::to_ne_bytes);
    bootloader[32..44].copy_from_slice(&mark.concat());
    if on {
        bootloader[44..52].copy_from_slice(b"startkey");
        bootloader[52..84].copy_from_slice(&key.id());
    }
    let app = key.sign_program(&MICRO, "app", &program(), "0.1.0");
    let app = app.unwrap();
    put_build(test, &MICRO, &bootloader, &app);
    bootloader
}

/// Puts these into the place of the last build.
fn put_build(test: &mut Test, layout: &FlashLayout, bootloader: &[u8], app: &[u8]) {
    let record = auris_pack::record(layout, "app", app.to_vec(), "0.1.0").unwrap();
    let flash = auris_pack::flash_image(layout, bootloader, app, &record).unwrap();
    let note = fs::read_to_string(test.folder.join("target/auris/flash.json")).unwrap();
    let crc = |flash: &[u8]| format!("\"crc32\":{}", auris_boot::crc32(flash));
    let note = note.replace(&crc(&test.flash), &crc(&flash));
    test.write("target/auris/flash.json", &note);
    fs::write(test.folder.join("target/auris/flash.bin"), &flash).unwrap();
    test.flash = flash;
}

/// Lets `auris start-key` run in this project.
fn prepare_keys(test: &Test) {
    for program in ["openssl", "git"] {
        let find = ["-c", &format!("command -v {program}")];
        let found = Command::new("sh").args(find).output().unwrap();
        let found = String::from_utf8(found.stdout).unwrap();
        symlink(found.trim(), test.folder.join("bin").join(program)).unwrap();
    }
    test.write("Cargo.toml", "[package]\nname = \"device\"\n");
}

fn start_key(test: &Test, name: &str) -> Output {
    let mut command = common::auris(&test.folder);
    command.env("PATH", test.folder.join("bin"));
    command.env("AURIS_HOME", test.folder.join("home"));
    command.args(["start-key", name, "--json"]);
    command.output().unwrap()
}

const PROGRAM: &str = "0x20000 no-reset";
const BOOTLOADER: &str = "0x1000 hard-reset";

#[test]
fn the_program_comes_first_and_the_reset_last() {
    let test = Test::new("order");
    let output = test.run(&["--no-build"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(test.order(), [PROGRAM, BOOTLOADER]);
    for (i, region) in auris_pack::written(&MICRO).iter().enumerate() {
        let written = fs::read(test.folder.join(format!("written-{}", i + 1))).unwrap();
        let expected = &test.flash[region.start as usize..region.end.unwrap() as usize];
        assert!(written == expected, "{}", region.name);
    }
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Wrote device 0.1.0 to "), "{text}");
    assert!(text.contains("0x012000 to 0x020000  radio calibration and factory data"));
}

/// The two writes on a chip of 4 MiB that is full of old data, for every layout.
#[test]
fn nothing_beyond_the_profile_is_written() {
    for (layout, order) in [
        (MICRO, [PROGRAM, BOOTLOADER]),
        (LITE_1M, ["0x10000 no-reset", BOOTLOADER]),
        (LITE_512K, ["0x10000 no-reset", BOOTLOADER]),
        (NANO, ["0x10000 no-reset", BOOTLOADER]),
    ] {
        let test = Test::with(&format!("layout-{}", layout.name), &layout);
        let output = test.run(&["--no-build"]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(test.order(), order);
        let mut written = vec![false; 4 << 20];
        for (i, (start, ..)) in test.writes().iter().enumerate() {
            let start = usize::from_str_radix(start.trim_start_matches("0x"), 16).unwrap();
            let bytes = fs::read(test.folder.join(format!("written-{}", i + 1))).unwrap();
            assert!(bytes == test.flash[start..][..bytes.len()]);
            // espflash erases whole sectors, so a part of one would reach further.
            assert_eq!((start % 4096, bytes.len() % 4096), (0, 0));
            written[start..][..bytes.len()].fill(true);
        }
        let end = written.iter().rposition(|w| *w).unwrap() + 1;
        let slot_b = layout.boot.slot_b.map_or(layout.size, |b| b.start);
        assert_eq!(end as u32, slot_b, "{}", layout.name);
        assert!(end as u32 <= layout.size);
        let data = [layout.settings, layout.crash_and_logs, layout.factory_data];
        for part in data.into_iter().chain(layout.update_progress) {
            let part = part.start as usize..part.end as usize;
            assert!(!written[part].contains(&true), "{}", layout.name);
        }
        let text = String::from_utf8(output.stdout).unwrap();
        let beyond = format!("{:#08x} to end       not used by this profile", layout.size);
        assert_eq!(text.contains(&beyond), layout.name != "micro", "{text}");
    }
}

/// A build stays in the folder when the settings change. It must not get to the board then.
#[test]
fn a_build_for_another_layout_is_refused() {
    for (layout, other) in ALL.iter().zip([MICRO, NANO, LITE_512K, LITE_1M]) {
        let test = Test::with("other-layout", layout);
        let settings = fs::read_to_string(test.folder.join("auris.toml")).unwrap();
        let new = Test::with("other-layout", &other);
        new.write("auris.toml", &settings);
        let output = new.run(&["--no-build"]);
        assert_fails(&output, 1, "other settings: profile was ");
        assert!(new.writes().is_empty());
    }
}

#[test]
fn a_broken_link_is_tried_again() {
    let test = Test::new("retry");
    let run = |outcomes: &str| {
        let _ = fs::remove_file(test.folder.join("log"));
        let mut command = test.command(&["--no-build"]);
        command.env("OUTCOMES", outcomes).output().unwrap()
    };
    let output = run("lost lost ok lost ok");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let expected = [PROGRAM, PROGRAM, PROGRAM, BOOTLOADER, BOOTLOADER];
    assert_eq!(test.order(), expected);

    // The old bootloader stays if the program does not get there.
    assert_fails(
        &run("lost lost lost"),
        3,
        "Communication error. The program",
    );
    assert_eq!(test.order(), [PROGRAM; 3]);
    assert_fails(&run("ok lost lost lost"), 3, "cannot write to the board");
    assert_eq!(test.order(), [PROGRAM, BOOTLOADER, BOOTLOADER, BOOTLOADER]);
    // Trying again does not help here.
    let message = "is not an ESP32: Chip provided with `-c/--chip` (esp32) does not match the detected chip (esp32c3)\n";
    assert_fails(&run("other-chip"), 1, message);
    assert_eq!(test.order(), [PROGRAM]);
    // There is no lsof in this PATH, so only espflash notices.
    assert_fails(&run("busy"), 1, "is in use by another program");
    assert_eq!(test.order(), [PROGRAM]);
}

/// The tools are those of the build, and not the choice of now.
#[test]
fn an_older_build_names_the_tools_that_made_it() {
    let test = Test::new("tools");
    let output = test.run(&["--no-build", "--dry-run"]);
    let said = |output: &Output| String::from_utf8(output.stderr.clone()).unwrap();
    assert!(said(&output).contains("Nothing says which tools made this build"));
    let note = fs::read_to_string(test.folder.join("target/auris/flash.json")).unwrap();
    let with = |gcc: &str, changed: bool| {
        let tools = format!(
            r#""tools":[{{"name":"esp32-compiler","version":"1.100.0.0","gcc":"{gcc}","chosen_by":"computer","override":{changed},"tested":{}}}]}}"#,
            !changed
        );
        test.write(
            "target/auris/flash.json",
            &note.replacen('}', &format!(",{tools}"), 1),
        );
        test.run(&["--no-build", "--dry-run", "--json"])
    };
    let output = with("16.1.0_20260609", false);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(said(&output), "");
    let output = with("15.2.0_1", true);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = said(&output);
    for part in [
        "This build was made with esp32-compiler 1.100.0.0 with GCC 15.2.0_1, set on this computer for all projects",
        "The choice is 1.100.0.0 with GCC 16.1.0_20260609, from the Auris release now",
    ] {
        assert!(text.contains(part), "{text}");
    }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["tools"][0]["gcc"], "15.2.0_1");
}

/// The same version of espflash from another place is another program, and it writes the board.
#[test]
fn an_override_that_came_after_the_build_is_named_before_the_board_is_written() {
    let test = Test::new("later");
    let note = fs::read_to_string(test.folder.join("target/auris/flash.json")).unwrap();
    let tools = r#""tools":[{"name":"espflash","version":"4.7.0","gcc":null,"chosen_by":"release","given_as":"version","override":false,"tested":true}]}"#;
    test.write(
        "target/auris/flash.json",
        &note.replacen('}', &format!(",{tools}"), 1),
    );
    let said = |output: &Output| String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(said(&test.run(&["--no-build", "--dry-run"])), "");
    let own = test.folder.join("bin/espflash");
    let mut command = test.command(&["--no-build", "--dry-run"]);
    let output = command.env("AURIS_ESPFLASH", &own).output().unwrap();
    let text = said(&output);
    let expected = "The choice is 4.7.0, set by AURIS_ESPFLASH, by its path now";
    assert!(text.contains(expected), "{text}");
    assert!(!text.contains(own.to_str().unwrap()), "{text}");
}

/// The file beside a release says what made it, and so does the last line of `ota sign`.
#[test]
fn a_signed_release_names_the_tools_of_its_build() {
    let test = Test::new("signed-tools");
    let note = fs::read_to_string(test.folder.join("target/auris/flash.json")).unwrap();
    let ota = |args: &[&str]| {
        let mut command = common::auris(&test.folder);
        command.env("PATH", test.folder.join("bin"));
        command.env("AURIS_HOME", test.folder.join("home"));
        let output = command.arg("ota").args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    // It asks Git whether it would take the key, so it needs the usual PATH.
    let key = common::auris(&test.folder)
        .env("AURIS_HOME", test.folder.join("home"))
        .args(["ota", "key", "flash-signed-tools"])
        .output()
        .unwrap();
    assert!(key.status.success(), "{key:?}");
    let file = test.folder.join("home/keys/flash-signed-tools.key");
    let key = file.to_str().unwrap().to_owned();
    for (changed, given_as, said) in [
        (false, "version", "tool     espflash 4.7.0\n"),
        (true, "version", "4.7.0, in place of the usual one"),
        (true, "path", "4.7.0, another one, chosen by its path"),
    ] {
        let tools = format!(
            r#"[{{"name":"espflash","version":"4.7.0","gcc":null,"given_as":"{given_as}","override":{changed}}}]"#
        );
        test.write(
            "target/auris/flash.json",
            &note.replacen('}', &format!(",\"tools\":{tools}}}"), 1),
        );
        let text = ota(&[
            "sign",
            "--product",
            "device",
            "--key",
            key.as_str(),
            "--no-build",
            "--epoch",
            "0",
        ]) + "\n";
        assert!(text.contains(said), "{text}");
        let about = fs::read(test.folder.join("target/auris/device-0.1.0.tools.json")).unwrap();
        let about: serde_json::Value = serde_json::from_slice(&about).unwrap();
        let tools: serde_json::Value = serde_json::from_str(&tools).unwrap();
        assert_eq!(about["tools"], tools);
    }
}

/// Cargo does not see another GCC, so `auris` takes away what the earlier one has made.
#[test]
fn another_gcc_takes_away_what_was_compiled() {
    let test = Test::new("other-gcc");
    // The stand-in compiles nothing, so the build stops right after.
    let build = || {
        let mut command = common::auris(&test.folder);
        command.env("PATH", test.folder.join("bin"));
        command.env("AURIS_HOME", test.folder.join("home"));
        let output = command.arg("build").output().unwrap();
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(text.contains("it does not compile"), "{text}");
        text
    };
    let marker = test.folder.join("target/xtensa-esp32-none-elf/marker");
    let put = || {
        fs::create_dir_all(marker.parent().unwrap()).unwrap();
        fs::write(&marker, "").unwrap();
    };
    put();
    let message = "so everything for the chip is built again";
    assert!(build().contains(message));
    assert!(!marker.exists());
    put();
    assert!(!build().contains(message));
    assert!(marker.exists());
    // The same version, but another file.
    let gcc = "sysroot/xtensa-esp-elf/1/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc";
    common::program(
        &test.folder.join(gcc),
        &format!("{}\n# another", common::GCC),
    );
    assert!(build().contains("The compiler or its GCC is not the one of the last build"));
    assert!(!marker.exists());
}

#[test]
fn a_dry_run_and_json() {
    let test = Test::new("dry");
    let output = test.run(&["--no-build", "--dry-run", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    for part in [
        r#""dry_run":true,"written":[{"name":"program and its record, slot A","start":131072,"end":1048576},"#,
        r#"{"name":"radio calibration and factory data","start":73728,"end":131072}"#,
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(text.contains(r#""port_problem":null"#), "{text}");
    // It shows the same without a board.
    let output = test.run(&["--no-build", "--dry-run", "--port", "/no/such/port"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("there is no port /no/such/port"), "{text}");
    let args = ["--no-build", "--dry-run", "--json", "--port=/no/such/port"];
    let text = String::from_utf8(test.run(&args).stdout).unwrap();
    let expected = r#""port":null,"port_problem":"there is no port /no/such/port."#;
    assert!(text.contains(expected), "{text}");
    assert!(test.writes().is_empty());

    let output = test.run(&["--no-build", "--json"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with(r#"{"ok":true,"name":"device","version":"0.1.0","port":"#));
    assert!(text.contains(r#""dry_run":false"#) && text.lines().count() == 1);
}

#[test]
fn the_port_comes_from_the_option_or_the_variable() {
    let test = Test::new("port");
    test.write("other", "");
    assert!(test.run(&["--no-build"]).status.success());
    assert!(test.run(&["--no-build", "--port=other"]).status.success());
    let ports: Vec<_> = test.writes().into_iter().map(|w| w.2).collect();
    let port = |name: &str| test.folder.join(name).display().to_string();
    // espflash runs in another folder, so it gets the whole path.
    assert_eq!(ports[1..3], [port("port"), port("other")]);

    let count = test.writes().len();
    let output = test.run(&["--no-build", "--port", "/no/such/port"]);
    assert_fails(&output, 3, "there is no port /no/such/port");
    assert_eq!(test.writes().len(), count);
}

#[test]
fn a_port_in_use_is_refused() {
    let test = Test::new("in-use");
    let _open = File::open(test.folder.join("port")).unwrap();
    let mut command = test.command(&["--no-build"]);
    command.env(
        "PATH",
        format!("{}/bin:/usr/sbin:/usr/bin", test.folder.display()),
    );
    let message = format!("(process {}). Close that program", std::process::id());
    assert_fails(&command.output().unwrap(), 1, &message);
    assert!(test.writes().is_empty());
}

#[test]
fn signed_start_goes_on_and_off_and_never_changes_unasked() {
    let mut test = Test::new("signed-start");
    prepare_keys(&test);
    let on = ["--no-build", "--signed-start", "on"];
    let off = ["--no-build", "--signed-start", "off"];
    assert_fails(
        &test.run(&["--signed-start", "maybe"]),
        2,
        "is on or off, not maybe",
    );
    assert_fails(&test.run(&on), 1, "`auris start-key` makes one");

    let made = start_key(&test, "device");
    assert_eq!(made.status.code(), Some(0), "{made:?}");
    let made: serde_json::Value = serde_json::from_slice(&made.stdout).unwrap();
    let file = PathBuf::from(made["private_key"].as_str().unwrap());
    assert!(file.ends_with("keys/device.start.pem"), "{made}");
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // No key is ever replaced.
    let before = fs::read(&file).unwrap();
    assert_eq!(start_key(&test, "device").status.code(), Some(1));
    assert!(fs::read(&file).unwrap() == before);
    assert_eq!(start_key(&test, "../device").status.code(), Some(2));

    // The last build has it off.
    assert_fails(
        &test.run(&on),
        1,
        "the last build has signed start off, and not on",
    );
    assert!(test.writes().is_empty());
    let on_board = signed_build(&mut test, &file, true);
    let output = test.run(&on);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let id = made["start_key"].as_str().unwrap();
    assert!(
        text.contains(&format!("signed with start key {id}")),
        "{text}"
    );
    // A power cut between them leaves a signed program with the bootloader that starts everything.
    assert_eq!(test.order(), [PROGRAM, BOOTLOADER]);

    // It stays on without the option, and an earlier build with it off is not written.
    fs::write(test.folder.join("on-board"), &on_board).unwrap();
    let output = test.run(&["--no-build", "--json"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(r#""signed_start":true"#), "{output:?}");
    signed_build(&mut test, &file, false);
    let _ = fs::remove_file(test.folder.join("log"));
    let message = "the last build has signed start off, and not on";
    assert_fails(&test.run(&["--no-build"]), 1, message);

    // Another key on the board, or no key here.
    let mut other = on_board.clone();
    other[52] ^= 1;
    fs::write(test.folder.join("on-board"), &other).unwrap();
    let message = "which is not the key of device on this computer. Nothing was written";
    assert_fails(&test.run(&["--no-build"]), 1, message);
    fs::write(test.folder.join("on-board"), &on_board).unwrap();
    fs::rename(&file, test.folder.join("away.pem")).unwrap();
    assert_fails(&test.run(&["--no-build"]), 1, message);
    assert!(test.writes().is_empty());

    // Off always works, so the owner of a device can rescue it without the key.
    let output = test.run(&off);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Signed start is off"), "{text}");
    assert_eq!(test.order(), [PROGRAM, BOOTLOADER]);

    // A key that others can read is no key.
    fs::rename(test.folder.join("away.pem"), &file).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_fails(&test.run(&on), 1, "device.start.pem");
}

/// `--release` and signed start both want a program without an open shell. Everything else only names it.
#[test]
fn no_release_with_an_open_shell_gets_to_a_board() {
    const OPEN: &str = "a shell, open to whoever has the cable";
    for (name, layout) in [("micro", &MICRO), ("nano", &NANO)] {
        let mut test = Test::with(&format!("shell-{name}"), layout);
        prepare_keys(&test);
        let made = start_key(&test, "device");
        let made: serde_json::Value = serde_json::from_slice(&made.stdout).unwrap();
        let file = PathBuf::from(made["private_key"].as_str().unwrap());
        let key = Key::read(&file).unwrap();
        for (kind, shell, refused) in [
            (None, "none", None),
            (Some(1), "open", Some("open to whoever has the cable")),
            (Some(2), "signed", None),
            (Some(3), "without-key", Some("nobody could use the shell")),
            (Some(7), "open", Some("open to whoever has the cable")),
        ] {
            let mut app = program();
            if let Some(kind) = kind {
                app.extend(b"\x01AurisShell\x01");
                app.extend([kind, 0, 0, 0]);
            }
            // Nothing signs an open shell any more, so that one gets the signature of a closed one. The message
            // has to name the shell all the same.
            let mut closed = app.clone();
            if shell == "open" {
                assert!(key.sign_program(layout, "app", &app, "0.1.0").is_err());
                closed[app.len() - 4] = 2;
            }
            let signed = key.sign_program(layout, "app", &closed, "0.1.0").unwrap();
            let signed = [&app[..], &signed[app.len()..]].concat();
            for app in [&app, &signed] {
                put_build(&mut test, layout, &[1; 64], app);
                let off = ["--no-build", "--signed-start", "off"];
                let output = test.run(&off);
                assert_eq!(output.status.code(), Some(0), "{output:?}");
                let text = String::from_utf8(output.stdout).unwrap();
                assert_eq!(text.contains(OPEN), shell == "open", "{name}: {text}");
                let json = test.run(&[&off[..], &["--json"]].concat());
                let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
                assert_eq!(
                    (&json["shell"], &json["open_shell"]),
                    (&shell.into(), &(shell == "open").into())
                );

                let _ = fs::remove_file(test.folder.join("log"));
                for args in [
                    &["--no-build", "--release", "--signed-start", "off"][..],
                    &["--no-build", "--signed-start", "on"],
                ] {
                    let output = test.run(args);
                    match refused {
                        Some(why) => assert_fails(&output, 1, why),
                        // This build has signed start off.
                        None if args.len() == 3 => {
                            assert_fails(&output, 1, "the last build has signed start off");
                        }
                        None => assert_eq!(output.status.code(), Some(0), "{output:?}"),
                    }
                }
                if refused.is_some() {
                    let log = fs::read_to_string(test.folder.join("log")).unwrap_or_default();
                    assert!(!log.contains("write-bin"), "{log}");
                }
            }
        }
    }
}

/// The port is an ordinary file here, so nobody answers. Only a program with the mark is asked.
#[test]
fn a_program_that_takes_the_time_gets_it() {
    const WARNING: &str = "warning: the device does not have the time, because ";
    let mut with_clock = program();
    with_clock.extend(b"\x01AurisClock\x01\0\0\0\0");
    let mut test = Test::new("takes-time");
    for (app, args, is_asked) in [
        (program(), &["--no-build"][..], false),
        (with_clock.clone(), &["--no-build"], true),
        (with_clock, &["--no-build", "--dry-run"], false),
    ] {
        put_build(&mut test, &MICRO, &[1; 64], &app);
        let output = test.run(args);
        // The board is written all the same.
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors.contains(WARNING), is_asked, "{errors}");
    }
}

/// A release that was built before its choice in auris.toml changed.
#[test]
fn an_old_release_with_another_shell_is_built_again() {
    let test = Test::new("changed-shell");
    let file = test.folder.join("target/auris/flash.json");
    let note = fs::read_to_string(&file).unwrap();
    let with = |release: bool, shell: &str| {
        let more = format!("{{\"release\":{release},\"shell\":\"{shell}\",");
        fs::write(&file, note.replacen('{', &more, 1)).unwrap();
    };
    with(true, "signed, with the commands look");
    let output = test.run(&["--no-build", "--release"]);
    assert_fails(&output, 1, "is a release with another choice for the shell");
    let mut settings = fs::read_to_string(test.folder.join("auris.toml")).unwrap();
    settings += "\n[services.shell]\nrelease = \"signed\"\n";
    test.write("auris.toml", &settings);
    // Now it is the same. A program without the feature `shell` has nothing to choose.
    for (release, shell) in [
        (true, "signed, with the commands look"),
        (true, "not chosen"),
        (false, "not chosen"),
    ] {
        with(release, shell);
        let output = test.run(&["--no-build", "--release"]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
    }
}

/// A write that was stopped must not turn signed start off, or leave it off, without a word.
#[test]
fn after_a_stopped_write_somebody_has_to_say_on_or_off() {
    let mut test = Test::new("stopped-write");
    prepare_keys(&test);
    let on = ["--no-build", "--signed-start", "on"];
    let run = |test: &Test, args: &[&str], outcomes: &str| {
        let _ = fs::remove_file(test.folder.join("log"));
        test.command(args)
            .env("OUTCOMES", outcomes)
            .output()
            .unwrap()
    };
    // Without a key there is no switch to lose, also on a new board.
    let new_board = vec![0xFF; 4096];
    fs::write(test.folder.join("on-board"), &new_board).unwrap();
    let output = run(&test, &["--no-build"], "ok ok");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("igned start"), "{text}");
    let output = run(&test, &["--no-build"], "lost lost lost");
    assert_fails(&output, 3, "and run `auris flash` again");

    assert_eq!(start_key(&test, "device").status.code(), Some(0));
    let file = test.folder.join("home/keys/device.start.pem");
    let off_bootloader = signed_build(&mut test, &file, false);
    let on_bootloader = signed_build(&mut test, &file, true);

    // The first or the second write breaks. The message has the whole command.
    fs::write(test.folder.join("on-board"), &off_bootloader).unwrap();
    let again = "and run `auris flash --signed-start on` again";
    assert_fails(&run(&test, &on, "lost lost lost"), 3, again);
    assert_fails(&run(&test, &on, "ok lost lost lost"), 3, again);
    // Also if it was on before, and nobody gave the option.
    fs::write(test.folder.join("on-board"), &on_bootloader).unwrap();
    let output = run(&test, &["--no-build"], "ok lost lost lost");
    assert_fails(&output, 3, again);

    // An erased first sector, a part of one, one of another system, and nothing at all.
    signed_build(&mut test, &file, false);
    let half = [&on_bootloader[..40], &[0xFF; 100]].concat();
    let foreign = [&[0xE9], &[0; 99][..]].concat();
    for there in [new_board, half, foreign, Vec::new()] {
        fs::write(test.folder.join("on-board"), there).unwrap();
        let output = run(&test, &["--no-build"], "ok ok");
        assert_fails(&output, 1, "nothing says whether signed start was on");
        assert!(test.writes().is_empty());
    }
    let output = run(&test, &["--no-build", "--signed-start", "off"], "ok ok");
    assert_eq!(output.status.code(), Some(0), "{output:?}");

    // A whole bootloader without a key is an answer, and people see it.
    fs::write(test.folder.join("on-board"), &off_bootloader).unwrap();
    let output = run(&test, &["--no-build"], "ok ok");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Signed start is off"), "{text}");
}

/// The build itself ends at the compiler, which is a stand-in. scripts/project_test.sh has a whole one.
#[test]
fn a_damaged_start_key_does_not_stop_turning_it_off() {
    let test = Test::new("damaged-key");
    prepare_keys(&test);
    fs::create_dir_all(test.folder.join("home/keys")).unwrap();
    let file = test.folder.join("home/keys/device.start.pem");
    fs::write(&file, "no key").unwrap();
    for mode in [0o600, 0o644] {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        let output = test.run(&["--signed-start", "off"]);
        assert_fails(&output, 1, "This program is not signed");
        assert_fails(&output, 1, "device does not compile");
        let output = test.run(&["--signed-start", "on"]);
        assert_fails(&output, 1, "device.start.pem");
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(!text.contains("does not compile"), "{text}");
    }
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let output = test.run(&["--dry-run"]);
    assert_fails(&output, 1, "move it away to build without a signature");
}

#[test]
fn another_espflash_is_refused() {
    let test = Test::new("version");
    for version in ["4.7.1", "4.7.0-dev"] {
        let mut command = test.command(&["--no-build"]);
        let output = command.env("FAKE_VERSION", version).output().unwrap();
        let message = format!(
            "Auris needs espflash 4.7.0, but the one in PATH says: espflash {version}. Run `auris setup`"
        );
        assert_fails(&output, 1, &message);
    }
    fs::remove_file(test.folder.join("bin/espflash")).unwrap();
    assert_fails(&test.run(&["--no-build"]), 1, "espflash is not installed");
}

#[test]
fn only_a_fitting_build_is_written() {
    let test = Test::new("fitting");
    // Without --no-build it compiles first, and that fails here.
    assert_fails(&test.run(&[]), 1, "device does not compile");
    assert!(!test.folder.join("target/auris/flash.bin").exists());
    assert_fails(
        &test.run(&["--no-build"]),
        1,
        "Leave out --no-build to build it again",
    );

    let test = Test::new("fitting");
    let note = fs::read_to_string(test.folder.join("target/auris/flash.json")).unwrap();
    for (key, now, then) in [
        ("name", "device", "pump"),
        ("version", "0.1.0", "0.2.0"),
        ("profile", "micro", "lite"),
        ("target", "esp32-wroom-32", "esp32-wrover"),
        ("auris", "/", "git+https://host/auris?tag=v0.1.0#12"),
    ] {
        let from = format!(r#""{key}":"{now}"#);
        assert!(note.contains(&from), "{note}");
        let changed = note.replace(&from, &format!(r#""{key}":"{then}"#));
        test.write("target/auris/flash.json", &changed);
        assert_fails(&test.run(&["--no-build"]), 1, &format!("{key} was {then}"));
    }
    test.write("target/auris/flash.json", "{");
    assert_fails(&test.run(&["--no-build"]), 1, "name was unknown");
    test.write("target/auris/flash.json", &note);

    let damaged = |at: usize| {
        let mut flash = test.flash.clone();
        flash[at] ^= 1;
        flash
    };
    let short = test.flash[..0x8_0000].to_vec();
    // The bootloader, the slot choice, the program, and a file that ends too soon.
    for bytes in [damaged(0x1000), damaged(0x1_0000), damaged(0x2_0022), short] {
        fs::write(test.folder.join("target/auris/flash.bin"), bytes).unwrap();
        assert_fails(&test.run(&["--no-build"]), 1, "flash.bin is damaged");
    }
    assert!(test.writes().is_empty());
}

#[test]
fn wrong_usage() {
    let test = Test::new("usage");
    for (args, message) in [
        (&["--erase"][..], "`flash` does not take --erase"),
        (&["device"], "`flash` does not take device"),
        (&["--no-build=yes"], "does not take --no-build=yes"),
        (&["--port"], "--port needs a value"),
        (&["--port", "--no-build"], "--port needs a value"),
        (&["--no-build", "--no-build"], "--no-build is there twice"),
        (&["--seconds", "3"], "need --monitor"),
        (&["--until", "x"], "need --monitor"),
        (&["--screen"], "need --monitor"),
        (&["--save", "x"], "need --monitor"),
        (
            &["--monitor", "--seconds", "soon"],
            "--seconds soon is not a number",
        ),
        (&["--monitor", "--dry-run"], "nothing to show"),
    ] {
        assert_fails(&test.run(args), 2, message);
    }
    let mut command = test.command(&["--port", "/no/such/port"]);
    let output = command.current_dir("/").output().unwrap();
    assert_fails(&output, 2, "there is no auris.toml in /");
    assert!(test.writes().is_empty());
}

#[test]
fn a_terminal_shows_a_spinner_that_leaves_nothing_behind() {
    let test = Test::new("spinner");
    let mut command = test.command(&["--no-build"]);
    command.env("OUTCOMES", "slow lost");
    let mut run = common::Terminal::start(command, 24, 100);
    // The line itself, and the spinner below it.
    run.wait_for("  Writing 1 of 2");
    assert_eq!(run.end(), Some(0));
    let text = run.screen.text();
    assert_eq!(run.screen.count("Writing 1 of 2"), 1, "{text}");
    assert_eq!(run.screen.count("Writing 2 of 2"), 1, "{text}");
    assert!(
        text.contains("\ntry 1 of 3 failed: Communication error\n"),
        "{text}"
    );
    assert!(text.contains("\nWritten in 1."), "{text}");
    assert!(run.screen.cursor_shown);

    // Ctrl-C during a write.
    let mut command = test.command(&["--no-build"]);
    command.env("OUTCOMES", "- - - slow");
    let mut run = common::Terminal::start(command, 24, 100);
    run.wait_for("  Writing 1 of 2");
    run.press(common::CTRL_C);
    assert_eq!(run.end(), None, "a signal ended it");
    assert!(run.screen.cursor_shown && run.echoes());
}

#[test]
fn flash_waits_for_whoever_has_the_board() {
    let test = Test::new("lock");
    // As `auris test` in another terminal, or scripts/board.py.
    let locks = test.folder.join("home/locks");
    fs::create_dir_all(&locks).unwrap();
    let lock = File::create(locks.join("port.lock")).unwrap();
    lock.lock().unwrap();
    test.write("home/locks/port.who", "`auris test` elsewhere");
    let mut command = test.command(&["--no-build"]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut flash = command.spawn().unwrap();
    let mut said = BufReader::new(flash.stderr.take().unwrap()).lines();
    let waits = said.find(|line| line.as_ref().unwrap().contains("Waiting for it"));
    let waits = waits.expect("it says that it waits").unwrap();
    assert!(
        waits.contains("in use by `auris test` elsewhere"),
        "{waits}"
    );
    thread::sleep(Duration::from_millis(300));
    assert!(test.order().is_empty());
    drop(lock);
    for line in said {
        line.unwrap();
    }
    assert!(flash.wait().unwrap().success());
    assert_eq!(test.order().len(), 2);

    // scripts/board.py holds it for what it runs, and says so.
    let lock = File::create(locks.join("port.lock")).unwrap();
    lock.lock().unwrap();
    let output = test
        .command(&["--no-build"])
        .env("AURIS_PORT_LOCKED", "other,port")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
