//! `auris monitor --screen` in a real terminal, with a pseudo-terminal in place of the board.
//! That has no reset lines, so a restart itself is tested only on a board.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::{fs::symlink, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::Command,
};

use common::{Board, CTRL_C, ENTER, ESC, Terminal, UP, auris};

const CTRL_Z: &str = "\x1a";

/// A board that can be unplugged: its port is a link in the folder.
struct Test {
    folder: PathBuf,
    board: Option<Board>,
}

impl Test {
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("screen-{name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let mut test = Self {
            folder,
            board: None,
        };
        test.plug_in();
        test
    }

    fn plug_in(&mut self) {
        let board = Board::new();
        symlink(&board.name, self.folder.join("port")).unwrap();
        self.board = Some(board);
    }

    fn unplug(&mut self) {
        fs::remove_file(self.folder.join("port")).unwrap();
        self.board = None;
    }

    fn print(&mut self, text: &str) {
        self.board.as_mut().unwrap().print(text.as_bytes());
    }

    fn command(&self, args: &[&str]) -> Command {
        self.board.as_ref().inspect(|board| board.unlock());
        let mut command = auris(&self.folder);
        // Without lsof, which would find this test.
        command.env("PATH", "");
        command.args(["monitor", "--port", "port", "--no-reset"]);
        command.args(args);
        command
    }

    /// Starts it, and waits until it shows the output.
    fn start(&self, args: &[&str]) -> Terminal {
        start(self.command(args), 12)
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap()
    }
}

fn start(mut command: Command, rows: u16) -> Terminal {
    command.arg("--screen");
    let mut terminal = Terminal::start(command, rows, 80);
    terminal.wait_for("following");
    terminal
}

/// The terminal is as before.
#[track_caller]
fn assert_given_back(terminal: &Terminal) {
    let screen = &terminal.screen;
    assert!(!screen.is_full() && screen.cursor_shown && screen.wraps);
    assert!(terminal.echoes());
}

#[track_caller]
fn assert_shown(terminal: &Terminal, parts: &[&str]) {
    let text = terminal.screen.text();
    for part in parts {
        assert!(text.contains(part), "{part:?} is not in\n{text}");
    }
}

fn numbered(lines: std::ops::Range<usize>) -> String {
    lines.map(|i| format!("line {i}\r\n")).collect()
}

#[test]
fn it_shows_scrolls_searches_and_pauses() {
    let mut test = Test::new("keys");
    let mut run = test.start(&[]);
    assert_shown(&run, &["Nothing has arrived from the board yet", "q quit"]);
    test.print("\x1b[32mI (12) boot: ready\x1b[0m\r\n");
    test.print(&numbered(0..30));
    run.wait_for("line 29");
    assert_shown(&run, &["connected", "31 lines │ port", "line 20\n"]);
    assert_eq!(run.screen.count("line 19"), 0);
    run.press(UP);
    assert_shown(&run, &["scrolled back", "line 19\n"]);
    assert_eq!(run.screen.count("line 29"), 0);

    run.press("/BOOT");
    assert_shown(&run, &["/BOOT"]);
    run.press("\x7f\x7f\x7f\x7fboot\r");
    assert_shown(&run, &["I (12) boot: ready", "1 of 1 line with \"boot\""]);
    run.press("G/line 1\r");
    assert_shown(&run, &["11 of 11 lines with \"line 1\"", "line 19"]);
    run.press("N");
    assert_shown(&run, &["10 of 11"]);
    run.press("nn");
    assert_shown(&run, &["This is the first", "line 1\n"]);
    run.press(ESC);
    assert_shown(&run, &["q quit"]);

    run.press("G ");
    test.print(&numbered(30..34));
    run.wait_for("paused, 4 new");
    assert_eq!(run.screen.count("line 30"), 0);
    run.press(" ");
    assert_shown(&run, &["following", "line 33"]);

    run.press("r");
    assert_shown(&run, &["This port has no reset line"]);
    run.press("q");
    assert_eq!(run.end(), Some(0));
    assert_given_back(&run);
    assert_shown(&run, &["Ended after", "with 35 lines"]);
}

#[test]
fn help_and_a_new_size() {
    let mut test = Test::new("size");
    let mut run = start(test.command(&[]), 24);
    test.print(&numbered(0..40));
    run.wait_for("line 39");
    run.press("?");
    assert_shown(
        &run,
        &["restart the board", "next, previous match", "Ctrl-C"],
    );
    println!("{}", run.screen.text());
    run.press("?");
    assert_eq!(run.screen.count("next, previous match"), 0);
    for (rows, columns) in [(8, 30), (2, 10), (1, 1), (30, 100)] {
        run.resize(rows, columns);
        run.press("");
    }
    assert_shown(&run, &["line 12\n", "line 39\n", "following"]);
    // The terminal may have cut the rows meanwhile.
    let cleared = |run: &Terminal| {
        String::from_utf8_lossy(&run.screen.raw)
            .matches("\x1b[2J")
            .count()
    };
    let before = cleared(&run);
    run.resize(10, 40);
    run.resize(30, 100);
    run.press("");
    assert!(cleared(&run) > before);
    assert_shown(&run, &["line 12\n", "line 39\n", "following"]);
    run.press(CTRL_C);
    assert_eq!(run.end(), Some(0));
    assert_given_back(&run);
}

#[test]
fn it_waits_for_a_board_that_is_gone() {
    let mut test = Test::new("gone");
    let command = test.command(&["--save", "all.log", "--screen"]);
    // The folder of the port has a long name.
    let mut run = Terminal::start(command, 12, 250);
    run.wait_for("following");
    test.print("before\nhalf");
    run.wait_for("half");
    test.unplug();
    run.wait_for("waiting for the board");
    assert_shown(&run, &["before", "--- lost the connection ---"]);
    // The keys work meanwhile.
    run.press("r");
    assert_shown(&run, &["The board is not connected"]);
    test.plug_in();
    run.wait_for("--- connected again ---");
    test.print("after\n");
    run.wait_for("after");
    assert_shown(&run, &[" connected "]);
    // A port that cannot be used, with the reason.
    test.unplug();
    fs::write(test.folder.join("port"), "").unwrap();
    run.wait_for("is not a serial port. Trying again");
    assert_shown(&run, &["connection lost"]);
    println!("{}", run.screen.text());
    // As without --screen, a board that is gone at the end is an error.
    run.press("q");
    assert_eq!(run.end(), Some(3));
    assert_given_back(&run);
    assert_shown(&run, &["error: lost the connection to"]);
    let lost = "--- lost the connection ---\n";
    assert_eq!(
        test.file("all.log"),
        format!("before\nhalf\n{lost}--- connected again ---\nafter\n{lost}")
    );
}

#[test]
fn nothing_from_the_board_controls_the_terminal() {
    let mut test = Test::new("codes");
    for no_color in [false, true] {
        let mut command = test.command(&[]);
        if no_color {
            command.env("NO_COLOR", "1");
        }
        let mut run = start(command, 12);
        test.board.as_mut().unwrap().print(
            b"\x1b]0;evil\x07\x1b[?1049l\x1b[5n\x1b[31mred\x1b[0m\xFF\xC2\x9B5n \x1bcend\x1bP+q\x1b\\\n",
        );
        run.wait_for("red\u{FFFD} end");
        run.press("/red\rq");
        assert_eq!(run.end(), Some(0));
        assert_given_back(&run);
        let raw = String::from_utf8_lossy(&run.screen.raw).into_owned();
        for code in ["evil", "\x1b]", "\x1bc", "\x1bP", "5n", "\u{9B}"] {
            assert!(!raw.contains(code), "{code:?}");
        }
        assert_eq!(raw.matches("\x1b[?1049l").count(), 1);
        // Without colours, only reversed text is left.
        let mut styles = raw
            .split("\x1b[")
            .skip(1)
            .filter_map(|rest| rest.split_once('m'))
            .filter(|(code, _)| code.chars().all(|c| c.is_ascii_digit() || c == ';'));
        let coloured = styles.any(|(code, _)| code != "0" && code != "7");
        assert_eq!(coloured, !no_color);
        assert_eq!(raw.contains("\x1b[31mred"), !no_color);
    }
}

#[test]
fn the_terminal_is_given_back_after_every_end() {
    let mut test = Test::new("ends");
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
        let mut run = test.start(&[]);
        assert!(run.screen.is_full() && !run.echoes());
        run.signal(signal);
        // The shell sees the same as from a command that does not catch it.
        assert_eq!(run.status().signal(), Some(signal));
        assert_given_back(&run);
    }
    let mut run = test.start(&[]);
    run.signal(libc::SIGINT);
    assert_eq!(run.end(), Some(0));
    assert_given_back(&run);

    let mut command = test.command(&[]);
    command.env("AURIS_TEST_PANIC", "1");
    let mut run = start(command, 12);
    test.print("a\n");
    assert_eq!(run.end(), Some(101));
    assert_given_back(&run);
    // Not on the screen that is gone.
    assert_shown(&run, &["a test asked for this"]);
}

#[test]
fn a_closed_window_ends_it() {
    let mut test = Test::new("closed");
    let mut run = test.start(&["--save", "all.log"]);
    test.print("one\nhalf");
    run.wait_for("half");
    assert_eq!(run.close().signal(), Some(libc::SIGHUP));
    assert_eq!(test.file("all.log"), "one\nhalf\n");
}

#[test]
fn an_unfinished_key_stops_nothing() {
    let mut test = Test::new("unfinished");
    // Alt-[ and Alt-O send this, and the last one is half a character.
    for key in [&b"\x1b["[..], b"\x1bO", b"\xc3"] {
        let mut run = test.start(&[]);
        run.press_bytes(key);
        test.print("two\n");
        run.wait_for("two");
        run.press(" ");
        assert_shown(&run, &["paused"]);
        run.press_bytes(key);
        run.signal(libc::SIGTERM);
        assert_eq!(run.status().signal(), Some(libc::SIGTERM));
        assert_given_back(&run);
    }
}

#[test]
fn limits_end_it_with_the_same_codes() {
    let mut test = Test::new("limits");
    let mut run = test.start(&["--until", "done", "--seconds", "20"]);
    test.print("tests do");
    test.print("ne\n");
    assert_eq!(run.end(), Some(0));
    assert_given_back(&run);
    for (args, key, message) in [
        (&["--until=done", "--seconds=1"][..], "", "before the end"),
        (&["--until=done"], "q", "before you quit"),
    ] {
        let mut run = test.start(args);
        run.press(key);
        assert_eq!(run.end(), Some(1));
        assert_given_back(&run);
        assert_shown(&run, &["the output did not contain \"done\"", message]);
    }
}

#[test]
fn ctrl_z_goes_back_to_the_shell() {
    ctrl_z_goes_back_to("/bin/sh", "stop");
}

/// This is `/bin/sh` on Debian and Ubuntu, and macOS has it too.
#[test]
fn ctrl_z_goes_back_to_dash() {
    if Path::new("/bin/dash").exists() {
        ctrl_z_goes_back_to("/bin/dash", "stop-dash");
    }
}

fn ctrl_z_goes_back_to(shell: &str, name: &str) {
    let mut test = Test::new(name);
    let mut shell = Command::new(shell);
    let settings = test.command(&["--screen"]);
    for (name, value) in settings.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    shell.env_remove("ENV").env("PS1", "ready> ");
    shell.current_dir(&test.folder).arg("-i");
    let mut run = Terminal::start(shell, 24, 80);
    run.wait_for("ready>");
    let line = format!(
        "'{}' monitor --port port --no-reset --screen{ENTER}",
        env!("CARGO_BIN_EXE_auris")
    );
    run.press(&line);
    run.wait_for("following");
    for i in 0..2 {
        run.press(CTRL_Z);
        run.wait_for("ready>");
        assert!(!run.screen.is_full() && run.screen.cursor_shown);
        run.press(&format!("echo in the shell {i}{ENTER}"));
        assert_shown(&run, &[&format!("\nin the shell {i}\n")]);
        run.press(&format!("fg{ENTER}"));
        run.wait_for("following");
        test.print(&format!("back {i}\n"));
        run.wait_for(&format!("back {i}"));
        assert!(run.screen.is_full());
    }
    // In the background it stays stopped, and goes on when it has the terminal.
    run.press(CTRL_Z);
    run.press(&format!("bg{ENTER}"));
    run.press(&format!("echo in the background{ENTER}"));
    assert_shown(&run, &["\nin the background\n"]);
    run.press(&format!("fg{ENTER}"));
    run.wait_for("following");
    assert_shown(&run, &["back 1"]);
    run.press("q");
    run.press(&format!("echo code $?{ENTER}"));
    run.wait_for("code 0");

    test.board.as_ref().unwrap().unlock();
    run.press(&line);
    run.wait_for("following");
    run.press(CTRL_Z);
    // The signal waits until the command goes on. bash sees to that itself, dash needs `bg`.
    run.press(&format!("kill %1; bg; wait; jobs{ENTER}"));
    run.press(&format!("echo left: $(jobs).{ENTER}"));
    run.wait_for("left: .");
    run.press(&format!("exit{ENTER}"));
    assert_eq!(run.end(), Some(0));
}

#[test]
fn a_signal_that_nothing_catches_stops_it() {
    let test = Test::new("stopped");
    // Stopped by a signal that no program can catch.
    let mut run = test.start(&[]);
    run.signal(libc::SIGSTOP);
    run.press("");
    run.signal(libc::SIGCONT);
    run.press("");
    let raw = String::from_utf8_lossy(&run.screen.raw).into_owned();
    assert_eq!(raw.matches("\x1b[?1049h").count(), 2);
    assert_shown(&run, &["following"]);
    run.press("q");
    assert_eq!(run.end(), Some(0));
}

#[test]
fn output_goes_to_a_file() {
    let mut test = Test::new("save");
    let mut run = test.start(&["--save", "all.log"]);
    assert_shown(&run, &["saves to all.log"]);
    test.print("\x1b[31mred\x1b[0m\r\nend");
    run.wait_for("end");
    // Complete lines are there at once.
    assert_eq!(test.file("all.log"), "red\n");
    run.press("s");
    assert_shown(&run, &["Saved 2 lines to auris-monitor-1.log"]);
    run.press("s");
    assert_shown(&run, &["auris-monitor-2.log"]);
    run.press("q");
    assert_eq!(run.end(), Some(0));
    for name in ["all.log", "auris-monitor-1.log", "auris-monitor-2.log"] {
        assert_eq!(test.file(name), "red\nend\n");
    }

    // One line, and a folder that cannot be written.
    let mut run = test.start(&[]);
    test.print("one\n");
    run.wait_for("one");
    run.press("s");
    assert_shown(&run, &["Saved 1 line to auris-monitor-3.log"]);
    run.press("q");
    assert_eq!(run.end(), Some(0));
    assert_shown(&run, &["with 1 line\n"]);
    // Found out before the port is opened, which says so in another way.
    let mut command = auris(&test.folder);
    command.args(["monitor", "--port", "none", "--save", "new/"]);
    let mut run = Terminal::start(command, 24, 200);
    assert_eq!(run.end(), Some(1));
    assert_shown(&run, &["cannot write the output to new/"]);

    // Plain output can be saved too. An old file stays, and nothing starts.
    let mut run = Terminal::start(test.command(&["--save", "all.log"]), 24, 200);
    assert_eq!(run.end(), Some(2));
    assert_shown(&run, &["all.log exists already"]);
    let mut run = Terminal::start(test.command(&["--save", "no/all.log"]), 24, 200);
    assert_eq!(run.end(), Some(2));
    assert_shown(&run, &["there is no folder for no/all.log"]);
    let args = ["--save=plain.log", "--until=done"];
    let mut run = Terminal::start(test.command(&args), 24, 80);
    std::thread::sleep(std::time::Duration::from_millis(900));
    test.print("\x1b[31mred\x1b[0m\r\ndone");
    assert_eq!(run.end(), Some(0));
    assert_eq!(test.file("plain.log"), "red\ndone\n");
}

#[test]
fn plain_output_stays_where_nobody_can_use_the_screen() {
    let mut test = Test::new("plain");
    let mut runs = Vec::new();
    for (name, value) in [("TERM", "dumb"), ("CI", "1"), ("AURIS_NO_INPUT", "1")] {
        let mut command = test.command(&["--screen"]);
        command.env(name, value);
        runs.push((command, 24, 80));
    }
    runs.push((test.command(&["--screen", "--no-input"]), 24, 80));
    runs.push((test.command(&["--screen", "--json"]), 24, 80));
    runs.push((test.command(&["--screen"]), 7, 80));
    runs.push((test.command(&["--screen"]), 24, 39));
    // Without the option, a big terminal gets plain output too.
    runs.push((test.command(&[]), 24, 80));
    for (mut command, rows, columns) in runs {
        command.arg("--until=done");
        let shown = format!("{command:?}");
        test.board.as_ref().unwrap().unlock();
        let mut run = Terminal::start(command, rows, columns);
        std::thread::sleep(std::time::Duration::from_millis(900));
        test.print("a \x1b[31mred\x1b[0m\ndone\n");
        assert_eq!(run.end(), Some(0), "{shown}");
        let raw = String::from_utf8_lossy(&run.screen.raw).into_owned();
        assert!(!raw.contains("\x1b[?1049h"), "{shown}");
        if shown.contains("--json") {
            assert!(raw.starts_with("{\"line\":\"a "), "{raw:?}");
            continue;
        }
        // Byte for byte, after the terminal has made every \n into \r\n.
        assert!(raw.ends_with("a \x1b[31mred\x1b[0m\r\ndone\r\n"), "{raw:?}");
        let explained = raw.replace("\r\n", "").contains("This is plain output");
        assert_eq!(explained, shown.contains("--screen"), "{raw:?}");
    }
}
