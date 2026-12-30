//! The time of day: `auris time`, and what `auris monitor` gives to a device that asks. The device at the other
//! end of the pseudo terminal has the real clock of `auris-clock`, and only its microseconds are made up.
#![cfg(unix)]

mod common;

use std::{
    fs::File,
    io::{Read, Write},
    os::fd::AsRawFd,
    path::Path,
    process::{Output, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::{self, JoinHandle, sleep},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use auris_clock::{
    Answer, Change, Clock, MAX_ANSWER, Moment, Reading, Source, Utc, What, requested,
};
use auris_link::{Input, Reader};
use common::{Board, MAKING, Terminal};

const HOUR: i64 = 3_600_000;

/// Milliseconds since 1970, by the clock of this computer.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    since.as_millis() as i64
}

struct Device {
    clock: Clock,
    start: Instant,
    /// How many times came, and how many of them it does not hear.
    heard: usize,
    deaf: usize,
}

impl Device {
    fn moment(&self) -> Moment {
        Moment {
            since_start: self.start.elapsed().as_micros() as u64,
            slept: 0,
        }
    }

    /// How far it is from this computer, in milliseconds.
    fn off(&self) -> Option<i64> {
        let ours = self.clock.now(self.moment())?;
        Some(ours.as_millis() as i64 - now())
    }

    fn take(&mut self, utc: Utc, number: u16) -> Vec<u8> {
        self.heard += 1;
        if self.heard <= self.deaf {
            return Vec::new();
        }
        let at = self.moment();
        let before = self.clock.now(at);
        let reading = Reading {
            utc,
            taken: at.since_start,
            within_ms: 1000,
            source: Source::Computer,
        };
        let what = match self.clock.offer(reading, at) {
            Ok(Change::First) => What::First,
            Ok(Change::Corrected) => What::Corrected,
            Ok(Change::Kept) => What::Kept,
            Ok(Change::Jumped(_)) => What::Jumped,
            Err(_) => What::Refused,
        };
        frame(what, before, self.clock.now(at), number)
    }
}

fn frame(what: What, before: Option<Utc>, now: Option<Utc>, number: u16) -> Vec<u8> {
    let answer = Answer {
        what,
        before,
        now,
        within_ms: 1000,
    };
    answer.frame(&mut [0; MAX_ANSWER], number).unwrap().to_vec()
}

/// What it sends when it starts.
fn wants() -> Vec<u8> {
    frame(What::Wants, None, None, 0)
}

/// Plays the device until it is dropped.
struct Running {
    board: Board,
    device: Arc<Mutex<Device>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Running {
    /// `off` is how wrong its time is, if it has one.
    fn new(off: Option<i64>, deaf: usize) -> Self {
        let mut device = Device {
            clock: Clock::UNKNOWN,
            start: Instant::now(),
            heard: 0,
            deaf: 0,
        };
        if let Some(off) = off {
            device.take(Utc::from_millis((now() + off) as u64), 0);
        }
        (device.heard, device.deaf) = (0, deaf);
        let board = Board::new();
        let device = Arc::new(Mutex::new(device));
        let stop = Arc::new(AtomicBool::new(false));
        let (mut line, inner, stopped) = (board.chip(), device.clone(), stop.clone());
        let thread = thread::spawn(move || play(&mut line, &inner, &stopped));
        Self {
            board,
            device,
            stop,
            thread: Some(thread),
        }
    }

    fn off(&self) -> Option<i64> {
        self.device.lock().unwrap().off()
    }

    fn heard(&self) -> usize {
        self.device.lock().unwrap().heard
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        let _ = self.thread.take().unwrap().join();
    }
}

fn play(line: &mut File, device: &Mutex<Device>, stop: &AtomicBool) {
    let mut reader = Reader::<64>::new();
    let mut bytes = [0; 256];
    while !stop.load(Relaxed) {
        let mut file = libc::pollfd {
            fd: line.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: the file is open, and the call only changes `file`.
        if unsafe { libc::poll(&mut file, 1, 20) } <= 0 {
            continue;
        }
        let Ok(count) = line.read(&mut bytes) else {
            sleep(Duration::from_millis(20));
            continue;
        };
        for &byte in &bytes[..count] {
            if let Some(Input::Frame(frame)) = reader.take(byte)
                && let Some(utc) = requested(&frame)
            {
                let answer = device.lock().unwrap().take(utc, frame.number);
                // Somebody else may print at the same time, but not into the middle.
                let text = [&b"before\n"[..], &answer, b"after\n"].concat();
                line.write_all(&text).unwrap();
            }
        }
    }
}

fn auris(args: &[&str]) -> Output {
    let making = MAKING.lock();
    let child = common::auris(Path::new("/"))
        // Without lsof, which would find this test.
        .env("PATH", "")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(making);
    child.wait_with_output().unwrap()
}

#[track_caller]
fn assert_ends(output: &Output, code: i32, stdout: &str, stderr: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    for (bytes, expected) in [(&output.stdout, stdout), (&output.stderr, stderr)] {
        let text = String::from_utf8_lossy(bytes);
        assert!(text.contains(expected), "{expected:?} is not in {text:?}");
    }
}

fn set(device: &Running, more: &[&str]) -> Output {
    device.board.unlock();
    auris(&[&["time", "set", "--port", &device.board.name], more].concat())
}

#[test]
fn time_set_says_what_the_device_did() {
    for (off, text, what) in [
        (None, "The device had no time. Now it is 20", "first"),
        (Some(0), "already has the right time, 20", "kept"),
        (
            Some(-3 * HOUR),
            "The device was wrong by 3 h. It said 20",
            "jumped",
        ),
        (
            Some(50 * 24 * HOUR),
            "The device was wrong by 50 days",
            "jumped",
        ),
    ] {
        let device = Running::new(off, 0);
        assert_ends(&set(&device, &[]), 0, text, "");
        assert!(device.off().unwrap().abs() < 1000, "{off:?}");
        assert_eq!(device.heard(), 1);

        let device = Running::new(off, 0);
        let output = set(&device, &["--json"]);
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(json["what"], what);
        assert_eq!(json["before_ms"].is_null(), off.is_none(), "{json}");
        assert!((json["now_ms"].as_i64().unwrap() - now()).abs() < 5000);
    }
}

#[test]
fn time_set_tries_again_and_ends() {
    // In light sleep, a device does not hear the first one.
    let device = Running::new(None, 2);
    let within = " UTC. It is right within 1 s\n";
    assert_ends(&set(&device, &[]), 0, within, "");
    assert_eq!(
        (device.heard(), device.off().unwrap().abs() < 1000),
        (3, true)
    );
    let device = Running::new(None, usize::MAX);
    assert_ends(&set(&device, &[]), 3, "", "no clock answers on");
    assert_eq!((device.heard(), device.off()), (5, None));
}

#[test]
fn monitor_gives_the_time_only_to_who_asks() {
    // `asks` is what the device sends while `auris monitor` listens.
    let damaged = {
        let mut frame = wants();
        frame[6] ^= 1;
        frame
    };
    let other = frame(What::Kept, None, None, 0);
    for (asks, gets) in [
        (wants(), true),
        (Vec::new(), false),
        (damaged.clone(), false),
        // The answer to somebody else.
        (other, false),
    ] {
        let is_damaged = asks == damaged;
        let mut device = Running::new(Some(-HOUR), 0);
        device.board.unlock();
        let making = MAKING.lock();
        let child = common::auris(Path::new("/"))
            .env("PATH", "")
            .args(["monitor", "--no-reset", "--until", "the end"])
            .args(["--seconds", "20", "--port", &device.board.name])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(making);
        sleep(Duration::from_millis(900));
        // In two pieces, with a line of the program around it.
        let text = [&b"one\n"[..], &asks, b"two\n"].concat();
        let (first, second) = text.split_at(text.len() / 2);
        device.board.print(first);
        device.board.print(second);
        sleep(Duration::from_millis(500));
        device.board.print(b"the end\n");
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(device.heard(), usize::from(gets));
        assert_eq!(device.off().unwrap().abs() < 1000, gets);
        let text = String::from_utf8_lossy(&output.stdout);
        let answered = if gets { "before\nafter\n" } else { "" };
        if is_damaged {
            // It may be something of the program, so it is shown.
            assert!(text.starts_with("one\n") && text.ends_with("two\nthe end\n"));
        } else {
            assert_eq!(text, format!("one\ntwo\n{answered}the end\n"));
        }
    }
}

#[test]
fn the_full_screen_gives_the_time_too() {
    let mut device = Running::new(None, 0);
    device.board.unlock();
    let mut command = common::auris(Path::new("/"));
    command
        .env("PATH", "")
        .args(["monitor", "--screen", "--no-reset"])
        .args(["--port", &device.board.name]);
    let mut terminal = Terminal::start(command, 12, 80);
    terminal.wait_for("following");
    let text = [&b"one\n"[..], &wants(), b"two\n"].concat();
    device.board.print(&text);
    terminal.wait_for("after");
    let shown = terminal.screen.text();
    assert!(shown.contains("one") && shown.contains("two"), "{shown}");
    assert!(device.off().unwrap().abs() < 1000);
    terminal.press("q");
    assert_eq!(terminal.end(), Some(0));
}

#[test]
fn time_zone_prints_the_line() {
    if !Path::new("/usr/share/zoneinfo/Europe/Berlin").exists() {
        return eprintln!("skipped: this computer has no database of time zones");
    }
    for (place, line) in [
        ("Europe/Berlin", "CET-1CEST,M3.5.0,M10.5.0/3"),
        ("Asia/Kolkata", "IST-5:30"),
        ("America/New_York", "EST5EDT,M3.2.0,M11.1.0"),
        ("UTC", "UTC0"),
    ] {
        let output = auris(&["time", "zone", place]);
        let expected = format!("[services.clock]\ntime_zone = \"{line}\"\n");
        assert_ends(&output, 0, &expected, "With this line, it is 20");
        let json = auris(&["time", "zone", place, "--json"]).stdout;
        let json: serde_json::Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(json["time_zone"], line);
        assert!(json["wrong_from_ms"].is_null(), "{json}");
    }
    for place in [
        "../../../etc/passwd",
        "/etc/passwd",
        "Europe//Berlin",
        "a b",
        "",
    ] {
        assert_ends(
            &auris(&["time", "zone", place]),
            2,
            "",
            "is not the name of a place",
        );
    }
    for place in ["Europe/Nowhere", "Europe"] {
        assert_ends(
            &auris(&["time", "zone", place]),
            2,
            "",
            "there is no time zone",
        );
    }
}
