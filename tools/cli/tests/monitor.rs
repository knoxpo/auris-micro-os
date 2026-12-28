//! `auris monitor` on a pseudo-terminal in place of a board. That has no reset lines, so the
//! restart itself is tested only on a board.
#![cfg(unix)]

mod common;

use std::{
    path::Path,
    process::{Child, Output, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use auris_log::{
    Value, Values,
    message::{MESSAGES, STATE, State},
};
use common::{Board, MAKING};

/// Starts the command, and waits until it has thrown away old data.
fn monitor(board: &Board, args: &[&str]) -> Child {
    board.unlock();
    let making = MAKING.lock();
    let child = common::auris(Path::new("/"))
        // Without lsof, which would find this test.
        .env("PATH", "")
        .args(["monitor", "--port", &board.name])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(making);
    sleep(Duration::from_millis(900));
    child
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
    let child = monitor(
        &board,
        &["--no-reset", "--until", "done", "--seconds", "20"],
    );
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
    let child = monitor(&board, &["--no-reset", "--seconds", "1.5"]);
    board.print(b"hello\n");
    assert_ends(child.wait_with_output().unwrap(), 0, "hello\n", "");
    let child = monitor(&board, &["--no-reset", "--seconds", "1.5", "--until=done"]);
    board.print(b"hello\n");
    let message = "the output did not contain \"done\" before the end";
    assert_ends(child.wait_with_output().unwrap(), 1, "hello\n", message);
}

#[test]
fn ctrl_c_ends_it_normally() {
    let mut board = Board::new();
    let child = monitor(&board, &["--no-reset", "--json"]);
    board.print(b"a \"b\"\r\nend");
    // SAFETY: the process is a child that nobody has waited for yet.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    let expected = format!(
        "{{\"line\":\"a \\\"b\\\"\"}}\n{{\"line\":\"end\"}}\n{{\"ok\":true,\"port\":{:?}}}\n",
        board.name
    );
    assert_ends(child.wait_with_output().unwrap(), 0, &expected, "");

    let child = monitor(&board, &["--no-reset", "--until", "done"]);
    // SAFETY: as above.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    assert_ends(child.wait_with_output().unwrap(), 1, "", "before Ctrl-C");
}

/// What a program sends for `log::warn!("tank {} is at {} C", 2, -61)`, with its state before it.
fn log_message() -> Vec<u8> {
    let state = State {
        build: [0x11; 8],
        next: 0,
        first: true,
    };
    let mut buffer = auris_log::Buffer::<256>::new();
    let values = Values::new(&[Value::Unsigned(2), Value::Signed(-61)]);
    buffer.put(0, 1_204_117, values.as_bytes());
    let mut message = [0; 100];
    let length = buffer.read(0, &mut message).length;
    let mut all = Vec::new();
    for (kind, bytes) in [
        (STATE, &state.to_bytes()[..]),
        (MESSAGES, &message[..length]),
    ] {
        let mut frame = [0; 200];
        let frame = auris_link::encode(&mut frame, kind, 0, |to| to.put(bytes));
        all.extend_from_slice(frame.unwrap_or_else(|_| panic!("too long")));
    }
    all
}

/// It works in every way of showing, stops at the text of a message, and saves it.
#[test]
fn log_messages_get_their_texts() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("log-texts");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let texts = folder.join("1111111111111111.txt");
    let text =
        "auris log texts 1 1111111111111111\n0x0000\twarn\tsrc/main.rs\t31\ttank {} is at {} C\n";
    std::fs::write(&texts, text).unwrap();
    let line = "    1.204117  warn   tank 2 is at -61 C  (src/main.rs:31)";
    let saved = folder.join("saved.txt");
    let mut board = Board::new();
    let args = [
        "--no-reset",
        "--seconds=20",
        "--until=at -61 C",
        "--log-texts",
    ];
    let args = [
        &args[..],
        &[folder.to_str().unwrap(), "--save", saved.to_str().unwrap()],
    ]
    .concat();

    let child = monitor(&board, &args);
    board.print(&[b"hello\n", &log_message()[..], b"bye\n"].concat());
    let shown = format!("hello\n{line}\nbye\n");
    assert_ends(child.wait_with_output().unwrap(), 0, &shown, "");
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), shown);

    let child = monitor(&board, &[&args[..5], &["--json"]].concat());
    board.print(&log_message());
    let json = format!(
        r#"{{"line":"{line}","log":{{"time_us":1204117,"level":"warn","text":"tank 2 is at -61 C","file":"src/main.rs","line":31}}}}"#
    );
    let shown = format!("{json}\n{{\"ok\":true,\"port\":\"{}\"}}\n", board.name);
    assert_ends(child.wait_with_output().unwrap(), 0, &shown, "");
}

#[test]
fn an_unplugged_board_is_reported() {
    let board = Board::new();
    let child = monitor(&board, &["--no-reset"]);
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
        let mut command = common::auris(Path::new("/"));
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

    let no_texts = ["--log-texts", "/no/such/file"];
    assert_ends(run(file, &no_texts), 2, "", "there is no /no/such/file");

    let board = Board::new();
    assert_ends(run(&board.name, &[]), 3, "", "cannot restart a board");
}
