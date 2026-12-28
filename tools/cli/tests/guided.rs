//! The menu and the questions, in a real terminal of several sizes.
#![cfg(unix)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use common::{BOARD_1, BOARD_2, CTRL_C, DOWN, ENTER, ESC, Screen, Terminal, UP, auris};

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const MENU: &str = "What do you want to do?";
const CANCELLED: &str = "Cancelled. Nothing was changed";

fn empty(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guided-{test}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// A project, with stand-ins for all programs that only note that they ran.
fn project(test: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let folder = empty(test);
    let status = auris(&folder)
        .args(["new", "device", "--profile", "micro", "--target"])
        .args(["esp32-wroom-32", "--os-path", REPOSITORY])
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    fs::create_dir(folder.join("bin")).unwrap();
    fs::create_dir(folder.join("dev")).unwrap();
    for name in ["rustup", "espflash", "lsof"] {
        let file = folder.join("bin").join(name);
        let log = folder.join("ran");
        let text = format!("#!/bin/sh\necho {name} >>'{}'\nexit 1\n", log.display());
        fs::write(&file, text).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    folder
}

fn command(folder: &Path, args: &[&str]) -> Command {
    let mut command = auris(&folder.join("device"));
    command.env("PATH", folder.join("bin"));
    command.env("AURIS_TEST_DEV", folder.join("dev"));
    command.args(args);
    command
}

fn terminal(command: Command) -> Terminal {
    Terminal::start(command, 24, 80)
}

/// The terminal is as before, and the reason is there once.
#[track_caller]
fn assert_cancelled(mut terminal: Terminal) {
    assert_eq!(terminal.end(), Some(130), "{}", terminal.screen.text());
    assert_eq!(terminal.screen.count(CANCELLED), 1);
    assert_eq!(terminal.screen.count("error"), 0);
    assert!(terminal.screen.cursor_shown);
    assert!(terminal.echoes());
}

/// Whether it shows this command with the path that it was started by, which may take two lines.
fn shows_command(terminal: &Terminal, args: &str) -> bool {
    let text = terminal.screen.text().replace('\n', "");
    text.contains(&format!("$ {} {args}", env!("CARGO_BIN_EXE_auris")))
}

#[test]
fn the_menu_fits_the_folder() {
    let folder = project("menu");
    let mut inside = terminal(command(&folder, &[]));
    inside.wait_for("Show every command");
    let text = inside.screen.text();
    for part in [
        "Auris Micro OS 0.",
        "Project device, profile micro, boards/device.toml",
        "flash and monitor  Build, write it to the board, and show its output",
        "Create another project",
    ] {
        assert!(text.contains(part), "{part:?} is not in {text}");
    }
    inside.press(ESC);
    assert_cancelled(inside);
    // Nothing ran and nothing was opened for the menu.
    assert!(!folder.join("ran").exists());

    fs::write(folder.join("device/auris.toml"), "schema = 2\n").unwrap();
    let mut broken = terminal(command(&folder, &[]));
    broken.wait_for("Show every command");
    let hint = "Project device. Its settings have a problem. Choose doctor to see it";
    assert!(broken.screen.text().contains(hint));
    broken.press(CTRL_C);
    assert_cancelled(broken);

    let mut outside = terminal(auris(&folder));
    outside.wait_for("Show every command");
    let text = outside.screen.text();
    assert!(
        !text.contains("Project") && !text.contains("monitor"),
        "{text}"
    );
    // The choice is shown as a command, and runs.
    outside.press(UP);
    for _ in 0..3 {
        outside.press(DOWN);
    }
    outside.press(ENTER);
    assert_eq!(outside.end(), Some(0));
    let text = outside.screen.text();
    assert!(shows_command(&outside, "help"), "{text}");
    assert!(text.contains("usage: auris <command>"), "{text}");
}

#[test]
fn a_key_never_prints_the_list_again() {
    let folder = project("sizes");
    for (rows, columns) in [(24, 80), (10, 80), (8, 40), (5, 40)] {
        let mut menu = Terminal::start(command(&folder, &[]), rows, columns);
        menu.wait_for("└");
        for _ in 0..10 {
            menu.press(DOWN);
        }
        for _ in 0..3 {
            menu.press(UP);
        }
        let start = &MENU[..16];
        let text = menu.screen.text();
        assert_eq!(menu.screen.count(start), 1, "{rows}x{columns}:\n{text}");
        // Before anything is chosen, the chosen line is on the screen.
        assert!(text.contains("● doctor"), "{rows}x{columns}:\n{text}");
        assert!(
            text.lines()
                .all(|line| line.chars().count() <= columns.into())
        );
        menu.press(CTRL_C);
        assert_cancelled(menu);
    }
    // In a list that is too long, typing finds the line, also after a word that fits none.
    let mut menu = Terminal::start(command(&folder, &[]), 10, 80);
    menu.wait_for("(type to filter)");
    menu.press("xyz");
    menu.press(ENTER);
    menu.press("\x7f\x7f\x7fdoctor");
    assert!(
        menu.screen.text().contains("● doctor"),
        "{}",
        menu.screen.text()
    );
    menu.press(ENTER);
    menu.end();
    assert!(shows_command(&menu, "doctor"));
}

#[test]
fn new_asks_for_the_size_of_lite() {
    let folder = empty("new lite");
    let mut new = auris(&folder);
    new.args(["new", "small", "--target", "esp32-wroom-32"]);
    let mut new = terminal(new);
    new.wait_for("How much flash may it take?");
    new.press(UP);
    new.press(ENTER);
    new.wait_for("How large is that flash?");
    new.press(DOWN);
    new.press(ENTER);
    assert_eq!(new.end(), Some(0), "{}", new.screen.text());
    let raw = String::from_utf8_lossy(&new.screen.raw).into_owned();
    assert!(
        raw.contains("--profile lite --flash-size 512KB --target"),
        "{raw}"
    );
    let settings = fs::read_to_string(folder.join("small/auris.toml")).unwrap();
    assert!(settings.contains("profile = \"lite\"\nflash_size = \"512KB\"\n"));

    // A size that no profile has can not become right by answering.
    let mut new = auris(&folder);
    new.args(["new", "other", "--flash-size", "3MB"]);
    let mut new = terminal(new);
    assert_eq!(new.end(), Some(2), "{}", new.screen.text());
    assert!(new.screen.text().contains("no profile takes 3MB of flash"));
}

#[test]
fn new_asks_only_for_what_is_missing() {
    // The folder has a space, and so may the one of the repository.
    let folder = empty("new with space");
    fs::write(folder.join("taken"), "").unwrap();
    let mut new = auris(&folder);
    new.arg("new");
    let mut new = terminal(new);
    new.wait_for("What is the project called?");
    new.press("taken\r");
    assert!(new.screen.text().contains("taken exists already"));
    new.press("\x7f\x7f\x7f\x7f\x7f9\r");
    assert!(new.screen.text().contains("cannot be a project name"));
    new.press("\x7fpump\r");
    new.wait_for("How much flash may it take?");
    // The list starts at micro, with a planned one below it.
    new.press(DOWN);
    new.press(ENTER);
    new.wait_for(
        "the profile micro-plus is planned and does not work yet. Use nano, lite or micro",
    );
    // It starts at micro again.
    new.press(ENTER);
    new.wait_for("Which board do you have?");
    assert!(
        new.screen
            .text()
            .contains("another board with this module, no wiring yet")
    );
    new.press(ENTER);
    assert_eq!(new.end(), Some(0), "{}", new.screen.text());
    let text = new.screen.text();
    assert!(text.contains("│ Created pump"), "{text}");
    assert!(text.contains("\nNext:\n  cd pump\n"), "{text}");

    // The command that it shows makes the same files elsewhere.
    let raw = String::from_utf8_lossy(&new.screen.raw).replace("\r\n", "\n");
    let shown = raw.split("The same without questions:\n").nth(1).unwrap();
    let shown = shown.lines().next().unwrap().trim();
    assert!(
        shown.contains("--board esp32-devkit-v1 --os-path"),
        "{shown}"
    );
    let other = empty("new again");
    let output = Command::new("sh")
        .args(["-c", shown])
        .current_dir(&other)
        .output();
    let output = output.unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let mut same = Command::new("diff");
    same.arg("-r")
        .args([folder.join("pump"), other.join("pump")]);
    let same = same.output().unwrap();
    assert!(same.status.success(), "{same:?}");
}

#[test]
fn board_init_asks_only_for_what_is_missing() {
    let folder = project("board-init");
    let file = folder.join("device/boards/lamp.toml");
    let mut init = terminal(command(&folder, &["board", "init"]));
    init.wait_for("What is the board called?");
    init.press("device\r");
    let text = init.screen.text();
    assert!(text.contains("boards/device.toml exists already"), "{text}");
    init.press("\x7f\x7f\x7f\x7f\x7f\x7flamp\r");
    init.wait_for("Which board do you have?");
    init.press(ESC);
    assert_cancelled(init);
    assert!(!file.exists());

    let mut init = terminal(command(&folder, &["board", "init", "lamp"]));
    init.wait_for("Which board do you have?");
    init.press(ENTER);
    assert_eq!(init.end(), Some(0), "{}", init.screen.text());
    let raw = String::from_utf8_lossy(&init.screen.raw).replace("\r\n", "\n");
    let shown = raw.split("The same without questions:\n").nth(1).unwrap();
    let shown = shown.lines().next().unwrap().trim();
    assert!(
        shown.ends_with("board init lamp --board esp32-devkit-v1"),
        "{shown}"
    );
    // The command that it shows makes the same file.
    let first = fs::read_to_string(&file).unwrap();
    fs::remove_file(&file).unwrap();
    let mut again = Command::new("sh");
    again
        .args(["-c", shown])
        .current_dir(folder.join("device/src"));
    assert!(again.output().unwrap().status.success());
    assert_eq!(fs::read_to_string(&file).unwrap(), first);
    // None of this needs another program.
    assert!(!folder.join("ran").exists());
}

#[test]
fn new_checks_what_is_there_before_the_first_question() {
    let folder = empty("new-check");
    fs::write(folder.join("taken"), "").unwrap();
    for (words, message) in [
        ("new --profile edge", "edge is planned"),
        ("new Pump", "cannot be a project name"),
        ("new taken", "taken exists already"),
        ("new --target esp8266", "no target esp8266"),
        ("new --os-path /no/such", "cannot open --os-path"),
        ("new --colour", "does not take --colour"),
    ] {
        let mut new = auris(&folder);
        new.args(words.split(' '));
        let mut new = terminal(new);
        assert_eq!(new.end(), Some(2), "{words}");
        let text = new.screen.text();
        assert!(text.contains(message) && !text.contains('◆'), "{text}");
    }
    // Cancelled at each question.
    for (answers, key) in [(0, ESC), (0, CTRL_C), (1, ESC), (2, CTRL_C)] {
        let mut new = auris(&folder);
        new.arg("new");
        let mut new = terminal(new);
        new.wait_for("What is the project called?");
        for answer in &["pump\r", ENTER][..answers] {
            new.press(answer);
        }
        new.press(key);
        assert_cancelled(new);
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn a_port_is_chosen_from_several() {
    let folder = project("ports");
    for name in [BOARD_1, BOARD_2, "cu.other"] {
        fs::write(folder.join("dev").join(name), "").unwrap();
    }
    for args in [&["monitor"][..], &["flash"], &["flash", "--no-build"]] {
        let mut ask = terminal(command(&folder, args));
        ask.wait_for("Which port is the board on?");
        ask.press(DOWN);
        let text = ask.screen.text();
        assert!(!text.contains("cu.other"), "{text}");
        // Before the build, so nothing ran yet.
        assert!(!folder.join("ran").exists());
        ask.press(CTRL_C);
        assert_cancelled(ask);
    }
    let mut ask = terminal(command(&folder, &["monitor"]));
    ask.wait_for("Which port is the board on?");
    ask.press(DOWN);
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(3));
    let text = ask.screen.text();
    assert!(
        text.contains(&format!("{BOARD_2} is not a serial port")),
        "{text}"
    );

    // An answer that is already there is not asked for.
    let port = folder.join("dev").join(BOARD_1);
    let mut given = command(&folder, &["monitor"]);
    given.env("AURIS_PORT", &port);
    let option = command(&folder, &["monitor", "--port", port.to_str().unwrap()]);
    let dry = command(&folder, &["flash", "--dry-run"]);
    for command in [given, option, dry] {
        let mut run = terminal(command);
        run.end();
        assert_eq!(run.screen.count("Which port"), 0, "{}", run.screen.text());
    }
}

#[test]
fn a_board_can_be_connected_while_it_asks() {
    let folder = project("connect");
    let mut ask = terminal(command(&folder, &["monitor"]));
    ask.wait_for("No board found. Connect it");
    ask.press(ENTER);
    assert_eq!(ask.screen.count("No board found"), 2, "it looked again");
    fs::write(folder.join("dev").join(BOARD_1), "").unwrap();
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(3));
    let text = ask.screen.text();
    assert!(
        text.contains(&format!("{BOARD_1} is not a serial port")),
        "{text}"
    );

    fs::remove_file(folder.join("dev").join(BOARD_1)).unwrap();
    let mut ask = terminal(command(&folder, &["flash"]));
    ask.wait_for("No board found. Connect it");
    ask.press(DOWN);
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(3));
    assert!(ask.screen.text().contains("no USB serial adapter found"));
}

#[test]
fn it_does_not_ask_when_nobody_can_answer() {
    let folder = project("quiet");
    fs::write(folder.join("dev").join(BOARD_1), "").unwrap();
    fs::write(folder.join("dev").join(BOARD_2), "").unwrap();
    let quiet = |screen: &Screen| assert!(!screen.text().contains('◆'), "{}", screen.text());
    for (args, message) in [
        (&[][..], "a command is missing"),
        (&["new"], "the name is missing"),
        (&["new", "pump"], "--profile is missing"),
        (&["monitor"], "there are several USB serial adapters"),
        (&["flash"], "there are several USB serial adapters"),
    ] {
        let mut runs: Vec<_> = ["--json", "--no-input"]
            .map(|option| command(&folder, &[args, &[option]].concat()))
            .into();
        let variables = [("AURIS_NO_INPUT", "1"), ("CI", "true"), ("TERM", "dumb")];
        for (name, value) in variables {
            let mut run = command(&folder, args);
            run.env(name, value);
            runs.push(run);
        }
        for run in runs {
            let shown = format!("{run:?}");
            let mut run = terminal(run);
            assert_eq!(run.end(), Some(2), "{shown}");
            quiet(&run.screen);
            // JSON is one line, which the window breaks.
            let text = run.screen.text().replace('\n', "");
            assert!(text.contains(message), "{shown}: {text}");
        }
        // Something else than a terminal on one side.
        for redirect in ["</dev/null", "2>errors", ">file"] {
            let mut run = command(&folder, &[]);
            let program = run.get_program().to_owned();
            run = {
                let mut shell = Command::new("/bin/sh");
                shell.envs(run.get_envs().filter_map(|(k, v)| Some((k, v?))));
                shell.current_dir(folder.join("device"));
                shell
                    .args(["-c", &format!("\"$0\" \"$@\" {redirect}")])
                    .arg(program)
                    .args(args);
                shell
            };
            let mut run = terminal(run);
            assert_eq!(run.end(), Some(2), "{redirect}");
            quiet(&run.screen);
        }
    }
    // These values mean no.
    let mut run = command(&folder, &[]);
    run.envs([("CI", "false"), ("AURIS_NO_INPUT", "0")]);
    let mut run = terminal(run);
    run.wait_for(MENU);
    run.press(ESC);
    assert_cancelled(run);
}

#[test]
fn no_color_means_none() {
    let folder = project("colour");
    for (no_color, colours) in [(false, true), (true, false)] {
        for args in [
            &[][..],
            &["update"],
            &["new", "pump", "--profile=micro", "--board=esp32-devkit-v1"],
        ] {
            let mut run = command(&folder, args);
            if no_color {
                run.env("NO_COLOR", "1");
            }
            let mut run = terminal(run);
            if args.is_empty() {
                run.wait_for(MENU);
                run.press(ESC);
            }
            run.end();
            assert_eq!(run.screen.has_colours(), colours, "{args:?}");
        }
        fs::remove_dir_all(folder.join("device/pump")).unwrap();
    }
}
