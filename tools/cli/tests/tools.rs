//! Several versions of the compiler side by side: `auris setup` and `auris tools` with stand-ins for
//! rustup and the archives. scripts/toolchains_test.sh does it with the real compiler.
#![cfg(unix)]

mod common;

use std::{
    fs::{self, File},
    io::Read,
    process::{Output, Stdio},
};

use common::{
    archives,
    computer::{Computer, GCC, NAME, RUST},
};
use serde_json::Value;

const ESP: &str = "rustup/toolchains/esp";
const OWN: &str = "home/toolchains/esp32-1.100.0.0-gcc-16.1.0_20260609";
const OTHER: &str = "1.99.0.0";

fn text(output: &Output) -> String {
    let out = String::from_utf8_lossy(&output.stdout);
    format!("{out}{}", String::from_utf8_lossy(&output.stderr))
}

#[track_caller]
fn assert_ends(output: &Output, code: i32, message: &str) {
    let text = text(output);
    assert_eq!(output.status.code(), Some(code), "{text}");
    assert!(text.contains(message), "{message:?} is not in {text}");
}

#[test]
fn another_toolchain_esp_stays_as_it_is() {
    let computer = Computer::new("foreign");
    computer.compiler(ESP, OTHER, &["15.2.0_1"]);
    let before = computer.everything(ESP);
    // The link of that installation to its libclang.
    let link = computer.0.join("person/.espup/esp-clang");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(computer.0.join(ESP), &link).unwrap();
    fs::write(computer.0.join("person/.profile"), "mine").unwrap();
    let person = computer.everything("person");
    let plan = computer.run("device", &["setup", "--dry-run"]);
    assert_ends(&plan, 0, "No toolchain that is there already changes");
    assert_ends(
        &computer.run("device", &["setup", "--yes"]),
        0,
        "Everything is installed",
    );
    // Compared with their checksums, and joined away from every toolchain that is there.
    let log = computer.read("curl.log");
    assert_eq!(log.lines().count(), 3, "{log}");
    let log = computer.read("scripts.log");
    let same = "--prefix=new --disable-ldconfig";
    let expected = format!("{same} --without=rust-docs-json-preview,rust-docs\n{same}\n");
    assert_eq!(log, expected);
    assert!(computer.has(&format!("{OWN}/lib/rustlib/src/lib.rs")));
    assert_eq!(computer.leads(NAME), computer.0.join(OWN));
    let mark = computer.read(&format!("{OWN}/auris-tool.toml"));
    assert!(
        mark.contains("version = \"1.100.0.0\"\ngcc = \"16.1.0_20260609\"\n"),
        "{mark}"
    );
    // Only the finished folder is left, and no settings for the shell anywhere.
    let names = |folder: &str| {
        let entries = fs::read_dir(computer.0.join(folder)).unwrap();
        let mut names: Vec<_> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names("home/toolchains"),
        ["esp32-1.100.0.0-gcc-16.1.0_20260609"]
    );
    assert_eq!(names("home"), ["rustup-names", "toolchains", "tools.lock"]);
    assert_eq!(computer.read("home/rustup-names"), format!("{NAME}\n"));
    assert_eq!(computer.everything("person"), person);
    assert_ends(
        &computer.run("device", &["setup", "--yes"]),
        0,
        "Everything is there already",
    );

    for args in [
        &["tools", "use", "esp32-compiler@esp"][..],
        &["tools", "use", "esp32-compiler@esp", "--all"],
        &["tools", "use", "esp32-compiler", "--reset"],
        &["tools", "use", "esp32-compiler", "--reset", "--all"],
        &["tools", "remove", "esp32-compiler@1.100.0.0", "--yes"],
    ] {
        assert_ends(&computer.run("device", args), 0, "");
        assert_eq!(computer.everything(ESP), before, "{args:?}");
    }
    assert!(!computer.has(OWN));
    assert!(fs::symlink_metadata(computer.0.join("rustup/toolchains").join(NAME)).is_err());
    let output = computer.run(
        "device",
        &["tools", "remove", "esp32-compiler@1.99.0.0", "--yes"],
    );
    assert_ends(&output, 1, "Auris did not install ESP32 compiler 1.99.0.0");
    assert_eq!(computer.everything(ESP), before);
}

#[test]
fn a_folder_with_a_space_and_an_equals_sign_is_fine() {
    let computer = Computer::new("odd");
    let home = computer.0.join("my = home");
    let mut setup = computer.command("", &["setup", "--yes"]);
    let output = setup.env("AURIS_HOME", &home).output().unwrap();
    assert_ends(&output, 0, "Everything is installed");
    let own = home.join("toolchains").join(NAME.replace("auris-", ""));
    assert_eq!(computer.leads(NAME), own);
    assert!(own.join("lib/rustlib/src/lib.rs").is_file());
}

#[test]
fn a_right_esp_is_used_until_somebody_changes_it() {
    let computer = Computer::new("right");
    computer.compiler(ESP, RUST, &[GCC, "17.0.0_1"]);
    let before = computer.everything(ESP);
    // Works at once, as before there were versions.
    assert_ends(&computer.run("device", &["build"]), 1, "cargo of 1.100.0.0");
    let output = computer.run("device", &["setup", "--yes"]);
    assert_ends(&output, 0, "leads to");
    assert!(!text(&output).contains("to download"));
    assert!(!computer.has("curl.log"));
    assert_eq!(computer.leads(NAME), computer.0.join(ESP));

    fs::remove_dir_all(computer.0.join(ESP)).unwrap();
    computer.compiler(ESP, OTHER, &["15.2.0_1"]);
    let newer = computer.everything(ESP);
    assert_ends(
        &computer.run("device", &["build"]),
        1,
        "Auris needs version 1.100.0.0 of the Rust compiler for the ESP32, but the `esp` toolchain is: rustc 1.100.0-nightly (0123 2026-11-16) (1.99.0.0). Run `auris setup`",
    );
    assert_ends(
        &computer.run("device", &["setup", "--yes"]),
        0,
        "Everything is installed",
    );
    assert_eq!(computer.leads(NAME), computer.0.join(OWN));
    assert_eq!(computer.everything(ESP), newer);
    assert_ne!(before, newer);

    // The right Rust with another GCC is not enough.
    let computer = Computer::new("other-gcc");
    computer.compiler(ESP, RUST, &["17.0.0_1"]);
    let message = "the linker xtensa-esp32-elf-gcc of GCC 16.1.0_20260609 is needed, but";
    assert_ends(&computer.run("device", &["build"]), 1, message);
    assert_ends(
        &computer.run("device", &["doctor"]),
        1,
        "problems found with: ESP32 linker",
    );
}

#[test]
fn a_foreign_toolchain_with_the_name_stops_setup() {
    let computer = Computer::new("name");
    let place = format!("rustup/toolchains/{NAME}");
    computer.compiler(&place, OTHER, &["15.2.0_1"]);
    let before = computer.everything(&place);
    for args in [&["setup", "--yes"][..], &["setup", "--dry-run"]] {
        let output = computer.run("device", args);
        assert_ends(&output, 1, "and Auris did not make it. It stays as it is");
    }
    assert_eq!(computer.everything(&place), before);
    // A link that somebody else made, also one that leads nowhere.
    fs::remove_dir_all(computer.0.join(&place)).unwrap();
    for to in ["elsewhere", "nowhere"] {
        computer.compiler("elsewhere", OTHER, &["15.2.0_1"]);
        let link = computer.0.join(&place);
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(computer.0.join(to), &link).unwrap();
        assert_ends(
            &computer.run("", &["setup", "--yes"]),
            1,
            "It stays as it is",
        );
        assert_eq!(fs::read_link(&link).unwrap(), computer.0.join(to));
    }
    assert!(!computer.has("curl.log"));

    // An unknown folder in the place of one of Auris.
    fs::remove_file(computer.0.join(&place)).unwrap();
    computer.compiler(OWN, OTHER, &["15.2.0_1"]);
    let before = computer.everything(OWN);
    assert_ends(
        &computer.run("", &["setup", "--yes"]),
        1,
        "Auris did not finish or make it",
    );
    assert_eq!(computer.everything(OWN), before);
}

#[test]
fn a_compiler_with_another_version_than_asked_is_not_kept() {
    let computer = Computer::new("wrong");
    archives::prepare(&computer.0, "9.9.9.9");
    let message =
        "the downloaded compiler is 9.9.9.9 with GCC 16.1.0_20260609, and not 1.100.0.0 with";
    assert_ends(&computer.run("", &["setup", "--yes"]), 1, message);
    let left = fs::read_dir(computer.0.join("home/toolchains"))
        .unwrap()
        .count();
    assert_eq!(left, 0);
    // One that was interrupted leaves its folder, which goes the next time.
    archives::prepare(&computer.0, RUST);
    fs::create_dir(computer.0.join("home/toolchains/.download-1")).unwrap();
    assert_ends(
        &computer.run("", &["setup", "--yes"]),
        0,
        "Everything is installed",
    );
    let left = fs::read_dir(computer.0.join("home/toolchains"))
        .unwrap()
        .count();
    assert_eq!(left, 1);
}

#[test]
fn a_copy_from_another_computer_needs_no_download() {
    let computer = Computer::new("copy");
    computer.compiler(OWN, RUST, &[GCC]);
    fs::write(computer.0.join(OWN).join("auris-tool.toml"), "schema = 1\n").unwrap();
    let before = computer.everything(OWN);
    let output = computer.run("", &["setup", "--yes"]);
    assert_ends(&output, 0, "ESP32 compiler 1.100.0.0   already there");
    assert_eq!(computer.leads(NAME), computer.0.join(OWN));
    assert_eq!(computer.everything(OWN), before);
    assert!(!computer.has("curl.log"));
}

#[test]
fn only_one_setup_changes_something_at_a_time() {
    let computer = Computer::new("lock");
    fs::create_dir(computer.0.join("home")).unwrap();
    let lock = File::create(computer.0.join("home/tools.lock")).unwrap();
    lock.lock().unwrap();
    let mut setup = computer.command("", &["setup", "--yes"]);
    let mut setup = setup
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = setup.stderr.take().unwrap();
    let mut start = [0; 30];
    said.read_exact(&mut start).unwrap();
    assert_eq!(&start, b"Another `auris` is changing th");
    assert!(!computer.has("curl.log"));
    // The other one has installed it in the meantime.
    computer.compiler(OWN, RUST, &[GCC]);
    lock.unlock().unwrap();
    let mut rest = String::new();
    said.read_to_string(&mut rest).unwrap();
    assert!(setup.wait().unwrap().success(), "{rest}");
    assert!(!computer.has("curl.log"), "{rest}");
    assert_eq!(computer.leads(NAME), computer.0.join(OWN));
}

/// What counts for the compiler: the version, and who decided.
fn counts(computer: &Computer, tool: usize, variables: &[(&str, &str)]) -> (String, String) {
    let mut command = computer.command("device", &["tools", "list", "--json"]);
    let output = command.envs(variables.iter().copied()).output().unwrap();
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    let used = &json["used"][tool];
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    (text(&used["wanted"]), text(&used["chosen_by"]))
}

/// proposals/toolchains.md has this table. From the last line to the first, each wins over the one before.
#[test]
fn each_line_of_the_table_wins_over_the_next_one() {
    let computer = Computer::new("order");
    for (version, gcc) in [
        (RUST, GCC),
        ("1.96.0.0", "14"),
        ("1.97.0.0", "14"),
        ("1.98.0.0", "14"),
        (OTHER, "14"),
    ] {
        computer.compiler(
            &format!("home/toolchains/esp32-{version}-gcc-{gcc}"),
            version,
            &[gcc],
        );
    }
    for version in ["4.3.0", "4.4.0", "4.5.0", "4.6.0"] {
        computer.espflash(&format!("home/tools/espflash-{version}/espflash"), version);
    }
    let check =
        |compiler: &str, espflash: &str, by: &str, who: &str, variables: &[(&str, &str)]| {
            let found = [
                counts(&computer, 0, variables),
                counts(&computer, 1, variables),
            ];
            let expected = |version: &str| (version.to_owned(), by.to_owned());
            assert_eq!(found, [expected(compiler), expected(espflash)]);
            let compiler = compiler.split("-gcc").next().unwrap();
            // Each command uses it, and says so. Cargo is a stand-in that compiles nothing.
            let run = |args: &[&str]| {
                let mut command = computer.command("device", args);
                text(&command.envs(variables.iter().copied()).output().unwrap())
            };
            let doctor = run(&["doctor"]);
            for line in [
                format!("ok       ESP32 compiler    {compiler}, {who}"),
                format!("ok       espflash          {espflash}, {who}"),
            ] {
                assert!(doctor.contains(&line), "{line:?} is not in {doctor}");
            }
            for args in [&["build"][..], &["build", "--json"]] {
                let build = run(args);
                assert!(build.contains(&format!("cargo of {compiler}\n")), "{build}");
                let is_shown = build.contains(&format!("ESP32 compiler {compiler} with GCC"))
                    && build.contains(&format!("espflash {espflash}, {who}"));
                assert_eq!(is_shown, by != "release", "{build}");
                let pins = build.contains("Without this choice it is 1.96.0.0 with GCC 14");
                assert_eq!(
                    pins,
                    by.starts_with("computer") || by == "environment",
                    "{build}"
                );
            }
        };
    let release = format!("{RUST}-gcc-{GCC}");
    check(&release, "4.7.0", "release", "from the Auris release", &[]);

    computer.project("device", "auris-esp32-1.96.0.0-gcc-14");
    let settings = computer.read("device/auris.toml") + "[tools]\nespflash = \"4.3.0\"\n";
    fs::write(computer.0.join("device/auris.toml"), settings).unwrap();
    check(
        "1.96.0.0-gcc-14",
        "4.3.0",
        "project",
        "named by the project",
        &[],
    );

    let choose = |args: &[&str]| {
        let output = computer.run("device", &[&["tools", "use"], args].concat());
        assert_ends(&output, 0, "");
    };
    choose(&["esp32-compiler@1.97.0.0", "--all"]);
    choose(&["espflash@4.4.0", "--all"]);
    check(
        "1.97.0.0",
        "4.4.0",
        "computer",
        "set on this computer for all projects",
        &[],
    );

    choose(&["esp32-compiler@1.98.0.0"]);
    choose(&["espflash@4.5.0"]);
    let who = "set on this computer for this project";
    check("1.98.0.0", "4.5.0", "computer-for-project", who, &[]);
    // Another project has only the choice for all.
    computer.project("other", "auris-esp32-1.96.0.0-gcc-14");
    assert_ends(&computer.run("other", &["build"]), 1, "cargo of 1.97.0.0");

    let variables = [("AURIS_ESP32_COMPILER", OTHER), ("AURIS_ESPFLASH", "4.6.0")];
    let doctor = |name: &str| format!("set by {name}");
    let found = [
        counts(&computer, 0, &variables),
        counts(&computer, 1, &variables),
    ];
    assert_eq!(found[0], (OTHER.into(), "environment".into()));
    assert_eq!(found[1], ("4.6.0".into(), "environment".into()));
    for args in [&["build"][..], &["doctor"]] {
        let mut command = computer.command("device", args);
        let said = text(&command.envs(variables).output().unwrap());
        assert!(said.contains(&doctor("AURIS_ESP32_COMPILER")), "{said}");
        assert!(said.contains(&doctor("AURIS_ESPFLASH")), "{said}");
    }

    // And back again.
    choose(&["esp32-compiler", "--reset"]);
    choose(&["espflash", "--reset"]);
    choose(&["esp32-compiler", "--reset", "--all"]);
    choose(&["espflash", "--reset", "--all"]);
    check(
        "1.96.0.0-gcc-14",
        "4.3.0",
        "project",
        "named by the project",
        &[],
    );
    choose(&["--pin"]);
    assert!(!computer.read("device/auris.toml").contains("tools"));
    assert!(
        computer
            .read("device/rust-toolchain.toml")
            .contains(&format!("channel = \"{NAME}\""))
    );
    let (version, by) = counts(&computer, 0, &[]);
    assert_eq!((version, by), (release, "project".into()));
}

#[test]
fn two_projects_with_two_versions_need_no_change_in_between() {
    let computer = Computer::new("two");
    computer.compiler(OWN, RUST, &[GCC]);
    computer.compiler(
        "home/toolchains/esp32-1.99.0.0-gcc-15.2.0_1",
        OTHER,
        &["15.2.0_1"],
    );
    computer.compiler(ESP, "1.98.0.0", &["14"]);
    computer.project("one", NAME);
    computer.project("two", "auris-esp32-1.99.0.0-gcc-15.2.0_1");
    for _ in 0..2 {
        assert_ends(&computer.run("one", &["build"]), 1, "cargo of 1.100.0.0");
        let output = computer.run("two", &["build"]);
        assert_ends(&output, 1, "cargo of 1.99.0.0");
        assert_ends(
            &output,
            1,
            "was tested only with 1.100.0.0 with GCC 16.1.0_20260609",
        );
        // An older project.
        assert_ends(&computer.run("device", &["build"]), 1, "cargo of 1.100.0.0");
    }
    // `setup` installs what the project names, beside the others.
    computer.project("three", "auris-esp32-1.97.0.0-gcc-13.1.0_1");
    assert_ends(
        &computer.run("three", &["build"]),
        1,
        "named by the project, but the `esp` toolchain",
    );
    assert_ends(
        &computer.run("three", &["setup", "--yes"]),
        0,
        "Everything is installed",
    );
    assert_ends(&computer.run("three", &["build"]), 1, "cargo of 1.97.0.0");
    let output = computer.run("", &["setup", "esp32-compiler@1.96.0.0", "--yes"]);
    assert_ends(&output, 0, "No project uses it because of that");
    // Before the question, and only for what has none.
    assert_ends(
        &output,
        0,
        "knows no checksum for ESP32 compiler 1.96.0.0 and source of its standard library 1.96.0.0, so",
    );
    assert!(computer.has("home/toolchains/esp32-1.96.0.0-gcc-16.1.0_20260609/auris-tool.toml"));
    assert_ends(&computer.run("one", &["build"]), 1, "cargo of 1.100.0.0");
}

#[test]
fn rustup_follows_a_choice_but_not_over_one_of_somebody_else() {
    let computer = Computer::new("follow");
    computer.compiler(OWN, RUST, &[GCC]);
    computer.compiler("my compiler", OTHER, &["9", "15", "14"]);
    let overrides = || computer.read("rustup/overrides");
    let device = computer.0.join("device");
    let device = device.display();
    let choose = |args: &[&str]| computer.run("device", &[&["tools", "use"], args].concat());
    assert_ends(
        &choose(&["esp32-compiler@1.100.0.0"]),
        0,
        "is used in this project, on this computer now",
    );
    assert_eq!(overrides(), format!("{device}\t{NAME}\n"));
    // The newest GCC counts, because a path names none. No path of a person is in the output of a build.
    assert_ends(
        &choose(&["esp32-compiler@../my compiler"]),
        0,
        "1.99.0.0 with GCC 15 is used",
    );
    let output = computer.run("device", &["build"]);
    assert_ends(
        &output,
        1,
        "warning: ESP32 compiler 1.99.0.0 with GCC 15, set on this computer",
    );
    assert!(!text(&output).contains("my compiler"));
    assert_ends(&choose(&["esp32-compiler", "--reset"]), 0, "is gone");
    assert_eq!(overrides(), "");

    let foreign = format!("{device}\tnightly\n");
    fs::write(computer.0.join("rustup/overrides"), &foreign).unwrap();
    assert_ends(
        &choose(&["esp32-compiler@1.100.0.0"]),
        0,
        "rustup has the override nightly for this folder",
    );
    assert_ends(&choose(&["esp32-compiler", "--reset"]), 0, "is gone");
    assert_eq!(overrides(), foreign);

    // One that somebody has set with the very name that Auris would give stays too, and so does one that
    // they set in place of the one of Auris.
    computer.compiler(ESP, RUST, &[GCC]);
    for theirs in ["esp", NAME] {
        let set = format!("{device}\t{theirs}\n");
        fs::write(computer.0.join("rustup/overrides"), &set).unwrap();
        assert_ends(
            &choose(&[&format!(
                "esp32-compiler@{}",
                if theirs == NAME { "1.100.0.0" } else { theirs }
            )]),
            0,
            "is used",
        );
        assert_ends(&choose(&["esp32-compiler", "--reset"]), 0, "is gone");
        assert_eq!(overrides(), set);
    }
    fs::write(computer.0.join("rustup/overrides"), "").unwrap();
    assert_ends(&choose(&["esp32-compiler@1.100.0.0"]), 0, "is used");
    let changed = format!("{device}\tesp\n");
    fs::write(computer.0.join("rustup/overrides"), &changed).unwrap();
    assert_ends(&choose(&["esp32-compiler", "--reset"]), 0, "is gone");
    assert_eq!(overrides(), changed);
}

#[test]
fn a_project_that_is_gone_does_not_hold_a_version() {
    let computer = Computer::new("gone");
    computer.compiler(OWN, RUST, &[GCC]);
    fs::write(computer.0.join(OWN).join("auris-tool.toml"), "").unwrap();
    computer.project("gone", NAME);
    assert_ends(
        &computer.run("gone", &["tools", "use", "esp32-compiler@1.100.0.0"]),
        0,
        "is used",
    );
    fs::remove_dir_all(computer.0.join("gone")).unwrap();
    let remove = ["tools", "remove", "esp32-compiler@1.100.0.0", "--yes"];
    let output = computer.run("device", &remove);
    assert_ends(&output, 0, "but that folder is gone, so it does not count");
    assert!(!computer.has(OWN));
}

#[test]
fn removing_only_a_name_asks_and_looks_at_the_choices_too() {
    let computer = Computer::new("name-only");
    computer.compiler(ESP, RUST, &[GCC]);
    assert_ends(&computer.run("device", &["setup", "--yes"]), 0, "leads to");
    computer.project("lamp", NAME);
    let used = ["tools", "use", "esp32-compiler@1.100.0.0"];
    assert_ends(&computer.run("lamp", &used), 0, "is used");
    let remove = ["tools", "remove", "esp32-compiler@1.100.0.0"];
    for more in [&[][..], &["--yes"]] {
        let output = computer.run("device", &[&remove[..], more].concat());
        assert_ends(&output, 1, "this computer uses ESP32 compiler 1.100.0.0");
        assert_eq!(computer.leads(NAME), computer.0.join(ESP));
    }
    let reset = ["tools", "use", "esp32-compiler", "--reset"];
    assert_ends(&computer.run("lamp", &reset), 0, "is gone");
    let output = computer.run("device", &remove);
    assert_ends(
        &output,
        2,
        "nothing was removed. Add --yes to delete the name",
    );
    assert_eq!(computer.leads(NAME), computer.0.join(ESP));
    let output = computer.run("device", &[&remove[..], &["--yes"]].concat());
    assert_ends(&output, 0, "Removed only the name");
}

/// A deletion that does not finish, as one that was interrupted.
#[test]
fn a_removal_that_stops_leaves_nothing_in_the_place_of_the_tool() {
    use std::os::unix::fs::PermissionsExt;
    let computer = Computer::new("stopped");
    computer.compiler(OWN, RUST, &[GCC]);
    fs::write(computer.0.join(OWN).join("auris-tool.toml"), "").unwrap();
    // Nobody can delete what is in it.
    let locked = |folder: &str, mode| {
        let folder = computer.0.join(folder).join("locked");
        if folder.is_dir() {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    fs::create_dir_all(computer.0.join(OWN).join("locked/inside")).unwrap();
    locked(OWN, 0o500);
    let remove = ["tools", "remove", "esp32-compiler@1.100.0.0", "--yes"];
    let output = computer.run("device", &remove);
    // For the next run of this test.
    for entry in fs::read_dir(computer.0.join("home/toolchains")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        locked(&format!("home/toolchains/{name}"), 0o700);
    }
    assert_ends(&output, 1, "cannot delete");
    assert!(!computer.has(OWN));
    assert_ends(
        &computer.run("device", &["setup", "--yes"]),
        0,
        "Everything is installed",
    );
}

#[test]
fn an_espflash_that_somebody_put_there_is_not_deleted() {
    let computer = Computer::new("espflash");
    computer.espflash("home/tools/espflash-4.8.0/espflash", "4.8.0");
    fs::write(computer.0.join("home/tools/espflash-4.8.0/notes"), "").unwrap();
    let remove = ["tools", "remove", "espflash@4.8.0", "--yes"];
    let output = computer.run("device", &remove);
    assert_ends(&output, 1, "Auris did not install espflash 4.8.0");
    assert!(computer.has("home/tools/espflash-4.8.0/notes"));
    // As an older `auris` left it, and then with the mark.
    fs::remove_file(computer.0.join("home/tools/espflash-4.8.0/notes")).unwrap();
    assert_ends(&computer.run("device", &remove), 0, "Removed espflash");
    computer.espflash("home/tools/espflash-4.8.0/espflash", "4.8.0");
    fs::write(
        computer.0.join("home/tools/espflash-4.8.0/auris-tool.toml"),
        "",
    )
    .unwrap();
    assert_ends(&computer.run("device", &remove), 0, "Removed espflash");
}

#[test]
fn what_is_missing_is_named_with_its_version() {
    let computer = Computer::new("missing");
    computer.project("new", NAME);
    for command in ["build", "doctor"] {
        let output = computer.run("new", &[command]);
        assert_ends(
            &output,
            1,
            "the Rust compiler for the ESP32 1.100.0.0 with GCC 16.1.0_20260609 is not on this computer, named by the project. Run `auris setup`",
        );
        assert!(!text(&output).contains("'esp'"), "{}", text(&output));
    }
    // `setup` cannot make the name `esp`, so `doctor` must not say that it does.
    computer.compiler(OWN, RUST, &[GCC]);
    let pin = "`auris tools use --pin` writes the one of this Auris release into the project";
    let output = computer.run("device", &["doctor"]);
    assert!(text(&output).contains(pin), "{}", text(&output));
    let output = computer.run("new", &["doctor"]);
    assert!(
        text(&output).contains("`auris setup` makes the name for it"),
        "{}",
        text(&output)
    );
}

#[test]
fn a_choice_says_what_it_leaves_open_and_waits_for_the_lock() {
    let computer = Computer::new("says");
    computer.compiler(OWN, RUST, &[GCC]);
    computer.compiler("home/toolchains/esp32-1.99.0.0-gcc-15", OTHER, &["15"]);
    let used = ["tools", "use", "esp32-compiler@1.99.0.0"];
    let output = computer.run("device", &used);
    assert_ends(
        &output,
        0,
        "This version of Auris was tested only with 1.100.0.0 with GCC 16.1.0_20260609",
    );
    let output = computer.run("device", &["tools", "use", "--pin"]);
    assert_ends(
        &output,
        0,
        "On this computer, another choice wins for ESP32 compiler",
    );
    // A path of another espflash with the same version is another program all the same.
    computer.espflash("mine", "4.7.0");
    let used = ["tools", "use", "espflash@../mine"];
    assert_ends(&computer.run("device", &used), 0, "");
    let output = computer.run("device", &["doctor"]);
    let line = "espflash          4.7.0, set on this computer for this project, by its path";
    assert!(text(&output).contains(line), "{}", text(&output));

    let lock = File::create(computer.0.join("home/tools.lock")).unwrap();
    lock.lock().unwrap();
    let mut chooser = computer.command("device", &["tools", "use", "espflash@../mine"]);
    let mut chooser = chooser
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = chooser.stderr.take().unwrap();
    let mut start = [0; 30];
    said.read_exact(&mut start).unwrap();
    assert_eq!(&start, b"Another `auris` is changing th");
    lock.unlock().unwrap();
    assert!(chooser.wait().unwrap().success());
}

#[test]
fn a_wrong_choice_changes_nothing() {
    let computer = Computer::new("wrong-choice");
    computer.compiler(OWN, RUST, &[GCC]);
    fs::write(computer.0.join(OWN).join("auris-tool.toml"), "").unwrap();
    for (args, code, message) in [
        (&["use"][..], 2, "say which tool and version"),
        (
            &["use", "python@3"],
            2,
            "there is no tool python. The tools are esp32-compiler and espflash",
        ),
        (
            &["use", "esp32-compiler@/no/such"],
            1,
            "there is no Rust compiler in /no/such",
        ),
        (
            &["use", "esp32-compiler@nothing"],
            1,
            "toolchain 'nothing' is not installed. Nothing was changed",
        ),
        (&["use", "espflash@esp"], 2, "esp is no version and no path"),
        (
            &["use", "esp32-compiler@1.5.0.0"],
            2,
            "nothing was installed. Add --yes",
        ),
        (&["use", "--pin", "--all"], 2, "--pin changes the project"),
        (
            &["use", "--pin", "esp32-compiler@esp"],
            2,
            "--pin takes only a version",
        ),
        (
            &["remove", "esp32-compiler@1.100.0.0"],
            2,
            "nothing was removed. Add --yes",
        ),
        (
            &["remove", "esp32-compiler@1.5.0.0"],
            1,
            "is not on this computer",
        ),
        (
            &["remove", "espflash@4.7.0"],
            1,
            "Auris did not install espflash 4.7.0",
        ),
    ] {
        assert_ends(
            &computer.run("device", &[&["tools"], args].concat()),
            code,
            message,
        );
    }
    assert!(!computer.has("home/tools.toml"));
    let output = computer.run("", &["tools", "use", "esp32-compiler@1.100.0.0"]);
    assert_ends(&output, 2, "there is no auris.toml");

    // What the computer has chosen stays.
    assert_ends(
        &computer.run("device", &["tools", "use", "esp32-compiler@1.100.0.0"]),
        0,
        "",
    );
    let output = computer.run(
        "",
        &["tools", "remove", "esp32-compiler@1.100.0.0", "--yes"],
    );
    assert_ends(&output, 1, "this computer uses ESP32 compiler 1.100.0.0");
    assert!(computer.has(OWN));
    // A typing mistake in the file is no silent choice.
    fs::write(
        computer.0.join("home/tools.toml"),
        "schema = 1\n[all]\nesp = \"x\"\n",
    )
    .unwrap();
    assert_ends(
        &computer.run("device", &["build"]),
        1,
        "there is no tool esp, in [all]",
    );
}
