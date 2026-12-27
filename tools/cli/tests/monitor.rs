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

    let board = Board::new();
    assert_ends(run(&board.name, &[]), 3, "", "cannot restart a board");
}
