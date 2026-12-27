//! `auris monitor` on a pseudo-terminal in place of a board. That has no reset lines, so the
//! restart itself is tested only on a board.

use std::{
    fs::File,
    io::Write,
    os::fd::{FromRawFd, OwnedFd},
    path::Path,
    process::{Child, Command, Output, Stdio},
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};

/// Held while files or processes are made. Otherwise the process of one test could inherit
/// the open board of another, and keep it plugged in.
static MAKING: Mutex<()> = Mutex::new(());

struct Board {
    /// What is written here arrives at the port.
    chip: File,
    /// Keeps the port alive while nobody else has it open.
    _port: OwnedFd,
    name: String,
}

impl Board {
    fn new() -> Self {
        let (mut chip, mut port, mut name) = (0, 0, [0; 128]);
        let none = std::ptr::null_mut();
        let _making = MAKING.lock();
        // SAFETY: `name` is longer than any name of a terminal, and the call opens both files.
        unsafe {
            let result = libc::openpty(&mut chip, &mut port, name.as_mut_ptr(), none, none.cast());
            assert_eq!(result, 0);
            for file in [chip, port] {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            Self {
                chip: File::from_raw_fd(chip),
                _port: OwnedFd::from_raw_fd(port),
                name: std::ffi::CStr::from_ptr(name.as_ptr())
                    .to_string_lossy()
                    .into_owned(),
            }
        }
    }

    /// Starts the command, and waits until it has thrown away old data.
    fn monitor(&self, args: &[&str]) -> Child {
        let making = MAKING.lock();
        let child = Command::new(env!("CARGO_BIN_EXE_auris"))
            // Without lsof, which would find this test.
            .env("PATH", "")
            .args(["monitor", "--port", &self.name])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(making);
        sleep(Duration::from_millis(900));
        child
    }

    fn print(&mut self, text: &[u8]) {
        self.chip.write_all(text).unwrap();
        sleep(Duration::from_millis(50));
    }
}

#[track_caller]
fn assert_ends(output: Output, code: i32, stdout: &str, stderr: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout);
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(stderr), "{stderr:?} is not in {text:?}");
}

#[test]
fn it_stops_at_the_text() {
    let mut board = Board::new();
    board.print(b"old\n");
    let start = Instant::now();
    let child = board.monitor(&["--no-reset", "--until", "done", "--seconds", "20"]);
    // In pieces, also of the text and of a character.
    for part in [&b"r\xC3"[..], b"\xBCn\r\ntests do", b"ne: 4\n"] {
        board.print(part);
    }
    assert_ends(
        child.wait_with_output().unwrap(),
        0,
        "r\u{fc}n\ntests done: 4\n",
        "",
    );
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn it_stops_at_the_time() {
    let mut board = Board::new();
    let child = board.monitor(&["--no-reset", "--seconds", "1.5"]);
    board.print(b"hello\n");
    assert_ends(child.wait_with_output().unwrap(), 0, "hello\n", "");
    let child = board.monitor(&["--no-reset", "--seconds", "1.5", "--until=done"]);
    board.print(b"hello\n");
    let message = "the output did not contain \"done\" before the end";
    assert_ends(child.wait_with_output().unwrap(), 1, "hello\n", message);
}

#[test]
fn ctrl_c_ends_it_normally() {
    let mut board = Board::new();
    let child = board.monitor(&["--no-reset", "--json"]);
    board.print(b"a \"b\"\r\nend");
    // SAFETY: the process is a child that nobody has waited for yet.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    let expected = format!(
        "{{\"line\":\"a \\\"b\\\"\"}}\n{{\"line\":\"end\"}}\n{{\"ok\":true,\"port\":{:?}}}\n",
        board.name
    );
    assert_ends(child.wait_with_output().unwrap(), 0, &expected, "");

    let child = board.monitor(&["--no-reset", "--until", "done"]);
    // SAFETY: as above.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    assert_ends(child.wait_with_output().unwrap(), 1, "", "before Ctrl-C");
}

#[test]
fn an_unplugged_board_is_reported() {
    let board = Board::new();
    let child = board.monitor(&["--no-reset"]);
    drop(board);
    assert_ends(
        child.wait_with_output().unwrap(),
        3,
        "",
        "lost the connection",
    );
}

#[test]
fn it_needs_a_serial_port() {
    let run = |port: &str, args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_auris"));
        command.env("PATH", "").args(["monitor", "--port", port]);
        command.args(args).output().unwrap()
    };
    assert_ends(run("/no/such/port", &[]), 3, "", "there is no port");
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("not-a-port");
    std::fs::write(&file, "").unwrap();
    let file = file.to_str().unwrap();
    assert_ends(run(file, &[]), 3, "", "is not a serial port");
    for value in ["0", "-1", "nan", "inf", "1e30"] {
        let value = format!("--seconds={value}");
        assert_ends(run(file, &[&value]), 2, "", "is not a number above 0");
    }

    let board = Board::new();
    assert_ends(run(&board.name, &[]), 3, "", "cannot restart a board");
}
