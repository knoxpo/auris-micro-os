//! `auris shell`, with the shell that the device runs on the other end of a pseudo terminal. Only the
//! chip below it is simulated.
#![cfg(unix)]

mod common;

use std::{
    fs::File,
    io::{Read, Write},
    os::fd::AsRawFd,
    path::Path,
    process::{Command, Output, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle, sleep},
    time::{Duration, Instant},
};

use auris_crash::{Kind, Record, Text};
use auris_link::{Reader, Receiver, encode, room};
use auris_shell::{
    Activity, BUFFER, Device, MAX_FRAME, NotChanged, Reply, Request, Shell, Sleep, State, Thread,
};
use common::{Board, CTRL_C, DOWN, ENTER, MAKING, Terminal, UP, auris};

/// What happens to a frame on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Arrives,
    Lost,
    Damaged,
    Doubled,
    /// Only the first half gets there.
    Cut,
    /// A few bytes in the middle are missing.
    Short,
    /// It comes only after the next one.
    Late,
}
use Fate::*;

const FATES: [Fate; 6] = [Lost, Damaged, Doubled, Cut, Short, Late];

/// What the commands reach.
struct Hardware {
    state: State,
    /// How often `priority` changed something.
    changes: usize,
    outputs_on: bool,
    /// Whether the outputs were off at each restart.
    restarts: Vec<bool>,
}

impl Device for Hardware {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        Some(([0, 3, 0], self.state))
    }

    fn uptime(&mut self) -> u64 {
        61_000_000
    }

    fn threads(&mut self, each: &mut dyn FnMut(usize, Thread)) {
        for number in 0..9 {
            each(
                number,
                Thread {
                    name: "worker",
                    priority: 7,
                    activity: Activity::Waiting,
                    stack_used: 1000 + number,
                    stack_size: 4096,
                },
            );
        }
    }

    fn crash(&mut self, before: u32) -> Option<Record> {
        let text = Text::new("worker");
        let record = Record {
            sequence: 1,
            ..Record::new(Kind::Panic, 5_000_000, text, "a\x1b[2Jb")
        };
        (before > 1).then_some(record)
    }

    fn set_priority(&mut self, thread: u8, _: u8) -> Result<&'static str, NotChanged> {
        match thread {
            0 => Err(NotChanged::System),
            1..9 => {
                self.changes += 1;
                Ok("worker")
            }
            _ => Err(NotChanged::NoThread),
        }
    }

    fn stop(&mut self) {
        self.outputs_on = false;
    }

    fn restart(&mut self) {
        self.restarts.push(!self.outputs_on);
        self.outputs_on = true;
    }

    fn power(&mut self, out: &mut dyn std::fmt::Write) -> std::fmt::Result {
        let sleep = Sleep::Deep {
            every: 900_000_000,
            woken: Some((true, 0)),
        };
        auris_shell::power(out, sleep, 0, |each| each("calibration", 14_000, 120_000))
    }
}

struct Chip {
    hardware: Hardware,
    line: Reader<BUFFER>,
    shell: Shell,
    /// A program without a shell.
    has_none: bool,
    /// Frames that came and went.
    requests: usize,
    replies: usize,
    /// What happens to the frame with this number.
    to_device: (usize, Fate),
    to_computer: (usize, Fate),
    late: [Option<Vec<u8>>; 2],
    /// The chip resets in place of taking this frame, or after it has run what is in it, but before the
    /// answer gets out.
    resets_at: Option<(usize, bool)>,
    /// From this frame on, the device takes everything, and no answer gets out.
    mute_from: usize,
    /// The program prints this before and after each frame.
    prints: &'static [u8],
}

impl Chip {
    fn new() -> Self {
        Self {
            hardware: Hardware {
                state: State::Confirmed,
                changes: 0,
                outputs_on: true,
                restarts: Vec::new(),
            },
            line: Reader::new(),
            shell: Shell::new("lamp"),
            has_none: false,
            requests: 0,
            replies: 0,
            to_device: (0, Arrives),
            to_computer: (0, Arrives),
            late: [None, None],
            resets_at: None,
            mute_from: usize::MAX,
            prints: b"the program prints this\n",
        }
    }

    fn reset(&mut self) {
        self.line = Reader::new();
        self.shell = Shell::new("lamp");
    }

    /// Takes one frame from the computer, and returns what the chip sends.
    fn take(&mut self, frame: &[u8]) -> Vec<u8> {
        let number = self.requests;
        self.requests += 1;
        if self.has_none {
            return self.prints.to_vec();
        }
        if self.resets_at == Some((number, false)) {
            self.reset();
            return b"ets Jul 29 2019\r\nstarting\n".to_vec();
        }
        let (at, fate) = self.to_device;
        let fate = if at == number { fate } else { Arrives };
        let arrives = bend(frame, fate, &mut self.late[0]);
        let mut out = Vec::new();
        for byte in arrives {
            let Some(input) = self.line.take(byte) else {
                continue;
            };
            let mut sent = Vec::new();
            let before = self.hardware.restarts.len();
            self.shell.take(&input, &mut self.hardware, &mut |bytes| {
                sent.push(bytes.to_vec());
            });
            for reply in sent {
                let (at, fate) = self.to_computer;
                let fate = match () {
                    () if number >= self.mute_from => Lost,
                    () if at == self.replies => fate,
                    () => Arrives,
                };
                self.replies += 1;
                out.extend(self.prints);
                out.extend(bend(&reply, fate, &mut self.late[1]));
            }
            out.extend(self.prints);
            if self.hardware.restarts.len() > before {
                self.reset();
            }
        }
        if self.resets_at == Some((number, true)) {
            self.reset();
            return b"ets Jul 29 2019\r\nstarting\n".to_vec();
        }
        out
    }
}

fn bend(frame: &[u8], fate: Fate, late: &mut Option<Vec<u8>>) -> Vec<u8> {
    let half = frame.len() / 2;
    let mut out = match fate {
        Arrives => frame.to_vec(),
        Lost => Vec::new(),
        Damaged => {
            let mut bytes = frame.to_vec();
            bytes[half] ^= 0x10;
            bytes
        }
        Doubled => [frame, frame].concat(),
        Cut => frame[..half].to_vec(),
        Short => [&frame[..half], &frame[half + 3..]].concat(),
        Late => return late.replace(frame.to_vec()).unwrap_or_default(),
    };
    out.extend(late.take().unwrap_or_default());
    out
}

/// A board that runs a program with a shell.
struct Running {
    board: Board,
    chip: Arc<Mutex<Chip>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Running {
    fn new(chip: Chip) -> Self {
        let board = Board::new();
        let mut line = board.chip();
        let chip = Arc::new(Mutex::new(chip));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (chip.clone(), stop.clone());
        let thread = thread::spawn(move || play(&mut line, &shared, &stopped));
        Self {
            board,
            chip,
            stop,
            thread: Some(thread),
        }
    }

    fn chip(&self) -> MutexGuard<'_, Chip> {
        self.chip.lock().unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        command(&self.board, args)
    }

    fn run(&self, args: &[&str]) -> Output {
        run(self.command(args))
    }

    fn open(&self) -> Terminal {
        let mut terminal = Terminal::start(self.command(&[]), 24, 100);
        terminal.wait_for("Ctrl-D ends");
        terminal.wait_for("\nlamp>");
        terminal
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.take().unwrap().join();
    }
}

fn command(board: &Board, args: &[&str]) -> Command {
    board.unlock();
    let mut command = auris(Path::new("/"));
    // Without `lsof`, which would find this test itself at the port.
    command.env("PATH", "");
    command.args(["shell", "--port", &board.name]);
    command.args(args);
    command
}

fn run(mut command: Command) -> Output {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let making = MAKING.lock();
    let child = command.spawn().unwrap();
    drop(making);
    child.wait_with_output().unwrap()
}

/// A device that says whatever a test wants, also what no shell of Auris says.
struct Played {
    board: Board,
    requests: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Played {
    /// `answer` gets each request with its number, and nothing every few milliseconds. It returns what the
    /// device sends.
    fn new(mut answer: impl FnMut(Option<(u16, Request)>) -> Vec<u8> + Send + 'static) -> Self {
        let board = Board::new();
        let mut line = board.chip();
        // What nobody reads is lost, as on a real line.
        // SAFETY: the file is open, and the calls only change its settings.
        unsafe {
            let settings = libc::fcntl(line.as_raw_fd(), libc::F_GETFL);
            libc::fcntl(line.as_raw_fd(), libc::F_SETFL, settings | libc::O_NONBLOCK);
        }
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (count, stopped) = (requests.clone(), stop.clone());
        let thread = thread::spawn(move || {
            let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
            let mut bytes = [0; 4096];
            while !stopped.load(Ordering::Relaxed) {
                let arrived = line.read(&mut bytes).unwrap_or(0);
                for &byte in &bytes[..arrived] {
                    let Some(frame) = receiver.take(byte) else {
                        continue;
                    };
                    let request = Request::read(&frame).unwrap();
                    count.fetch_add(1, Ordering::Relaxed);
                    let _ = line.write(&answer(Some((frame.number, request))));
                }
                let _ = line.write(&answer(None));
                sleep(Duration::from_millis(5));
            }
        });
        Self {
            board,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn wait_for_requests(&self, count: usize) {
        let end = Instant::now() + Duration::from_secs(20);
        while self.requests.load(Ordering::Relaxed) < count {
            assert!(Instant::now() < end, "no request came");
            sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.take().unwrap().join();
    }
}

fn frame(number: u16, reply: Reply) -> Vec<u8> {
    let mut buffer = [0; room(MAX_FRAME)];
    let bytes = encode(&mut buffer, reply.kind(), number, |to| reply.write(to));
    bytes.unwrap().to_vec()
}

fn opened(number: u16, session: u32, minor: u16, commands: u8) -> Vec<u8> {
    let reply = Reply::Opened {
        session,
        version: [0, minor, 0],
        state: State::Confirmed,
        commands,
        name: "lamp",
    };
    frame(number, reply)
}

fn listed(number: u16, name: &str) -> Vec<u8> {
    let reply = Reply::Command {
        app: "",
        name,
        arguments: "",
        help: "Helps",
    };
    frame(number, reply)
}

fn play(line: &mut File, chip: &Mutex<Chip>, stop: &AtomicBool) {
    let mut bytes = [0; 4096];
    let mut frame = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let mut file = libc::pollfd {
            fd: line.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: the file is open, and the call only changes `file`.
        if unsafe { libc::poll(&mut file, 1, 5) } <= 0 {
            continue;
        }
        let count = line.read(&mut bytes).unwrap_or(0);
        for &byte in &bytes[..count] {
            // Everything from the computer is a frame, with a zero at both ends.
            frame.push(byte);
            if byte == 0 && frame.len() > 1 {
                let out = chip.lock().unwrap().take(&frame);
                frame.clear();
                let _ = line.write_all(&out);
            }
        }
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[track_caller]
fn assert_ends(output: &Output, code: i32, stdout: &str, stderr: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert_eq!(text(&output.stdout), stdout, "{output:?}");
    assert!(text(&output.stderr).contains(stderr), "{output:?}");
}

/// Does this with each number, eight at a time, because most of the time they wait.
fn all(count: usize, test: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number >= count {
                        return;
                    }
                    test(number);
                }
            });
        }
    });
}

#[test]
fn a_script_gets_the_output_and_an_exit_code() {
    let board = Running::new(Chip::new());
    let changed = "worker has priority 5 until the next restart\n";
    assert_ends(&board.run(&["priority 1 5"]), 0, changed, "");
    let output = board.run(&[" version "]);
    assert_ends(&output, 0, "lamp 0.3.0, confirmed\n", "");
    assert_eq!(
        text(&output.stderr),
        "",
        "what the program prints is left out"
    );
    assert_ends(&board.run(&["uptime"]), 0, "1 min 1 s\n", "");
    assert_eq!(text(&board.run(&["threads"]).stdout).lines().count(), 10);
    let crash = text(&board.run(&["crashes"]).stdout);
    assert!(crash.contains("a [2Jb"), "{crash}");
    let help = text(&board.run(&["help"]).stdout);
    for name in [
        "crashes", "help", "power", "priority", "restart", "threads", "uptime", "version",
    ] {
        assert!(help.lines().any(|line| line.starts_with(name)), "{help}");
    }

    let system = "belongs to the system";
    assert_ends(&board.run(&["priority 0 5"]), 1, "", system);
    assert_ends(&board.run(&["thread"]), 2, "", "no such command");
    for wrong in ["threads 1", "priority 1", "priority 1 31"] {
        assert_ends(&board.run(&[wrong]), 2, "", "does not take these arguments");
    }
    assert_eq!(board.chip().hardware.changes, 1);

    assert_ends(
        &board.run(&["uptime", "--json"]),
        0,
        "{\"ok\":true,\"output\":\"1 min 1 s\",\"missing_bytes\":0}\n",
        "",
    );
    let failed = text(&board.run(&["priority 0 5", "--json"]).stdout);
    assert!(failed.contains("\"exit_code\":1") && failed.contains(system));
}

/// These never get to the device.
#[test]
fn a_line_that_no_device_takes_is_refused_at_once() {
    let board = Running::new(Chip::new());
    let long = "x".repeat(121);
    for (args, why) in [
        (&["priority", "1", "5"][..], "takes one command"),
        (&[""], "is empty"),
        (&["  "], "is empty"),
        (&["thr\u{e9}ads"], "only ASCII"),
        (&["threads\nrestart"], "only ASCII"),
        (&[&long], "at most 120"),
        (&["--json"], "needs a command"),
        (&[], "nobody can type here"),
    ] {
        let output = board.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        let said = text(&output.stdout) + &text(&output.stderr);
        assert!(said.contains(why), "{args:?}: {said}");
    }
    assert_eq!(board.chip().requests, 0);
}

/// Each frame of a command in both directions, with everything that can happen to it. The command runs
/// once, and the computer says that it worked and what is missing.
#[test]
fn a_command_runs_once_whatever_happens_to_a_frame() {
    // Open and Run, then two more that are asked again. And Opened, Output and Ended.
    let places = [(true, 3), (false, 4)].map(|(to_device, count)| {
        (0..count).flat_map(move |at| FATES.map(|fate| (to_device, at, fate)))
    });
    let cases: Vec<_> = places.into_iter().flatten().collect();
    all(cases.len(), |number| {
        let case = cases[number];
        let (to_device, at, fate) = case;
        let mut chip = Chip::new();
        if to_device {
            chip.to_device = (at, fate);
        } else {
            chip.to_computer = (at, fate);
        }
        let board = Running::new(chip);
        let output = board.run(&["priority 1 5"]);
        assert_eq!(output.status.code(), Some(0), "{case:?}: {output:?}");
        assert_eq!(board.chip().hardware.changes, 1, "{case:?}");
        let whole = text(&output.stdout) == "worker has priority 5 until the next restart\n";
        let said = text(&output.stderr).contains("bytes of the output got lost here");
        assert!(whole != said, "{case:?}: {output:?}");
        // Only the frame with the output can be missing.
        assert!(whole || (!to_device && at == 1), "{case:?}");
    });
}

/// The device restarts after the command. If its answer was spoiled, nobody asks for another restart.
#[test]
fn a_restart_happens_once() {
    let mut cases = vec![(0, Arrives)];
    cases.extend((0..3).flat_map(|at| FATES.map(|fate| (at, fate))));
    all(cases.len(), |number| {
        let (at, fate) = cases[number];
        let mut chip = Chip::new();
        chip.to_computer = (at, fate);
        let board = Running::new(chip);
        let output = board.run(&["restart"]);
        assert_eq!(board.chip().hardware.restarts, [true], "{at}, {fate:?}");
        let known = at != 2 || fate == Doubled;
        let expected = if known { 0 } else { 3 };
        assert_eq!(
            output.status.code(),
            Some(expected),
            "{at}, {fate:?}: {output:?}"
        );
        assert_eq!(text(&output.stderr).contains("nobody knows if"), !known);
    });
}

#[test]
fn a_restart_is_refused_on_trial() {
    let mut chip = Chip::new();
    chip.hardware.state = State::OnTrial;
    let board = Running::new(chip);
    assert_ends(&board.run(&["restart"]), 1, "", "still on trial");
    assert!(board.chip().hardware.restarts.is_empty());
}

#[test]
fn it_says_when_nobody_knows_if_the_command_ran() {
    // The chip resets in place of the command, and right after it.
    for (after, changes) in [(false, 0), (true, 1)] {
        let mut chip = Chip::new();
        chip.resets_at = Some((1, after));
        let board = Running::new(chip);
        let output = board.run(&["priority 1 5"]);
        assert_ends(&output, 3, "", "nobody knows if this command ran");
        assert_eq!(board.chip().hardware.changes, changes);
    }
    // It runs the command, and no answer comes, however often `auris` asks.
    let mut chip = Chip::new();
    chip.mute_from = 1;
    let board = Running::new(chip);
    let output = board.run(&["priority 1 5"]);
    assert_ends(&output, 3, "", "nobody knows if this command ran");
    assert!(board.chip().requests > 5);
    assert_eq!(board.chip().hardware.changes, 1);
    // Before that, it did not even get the command.
    let mut chip = Chip::new();
    chip.resets_at = Some((0, false));
    let board = Running::new(chip);
    assert_eq!(board.run(&["priority 1 5"]).status.code(), Some(0));
    assert_eq!(board.chip().hardware.changes, 1);
}

#[test]
fn inspect_power_asks_the_device() {
    let board = Running::new(Chip::new());
    let inspect = |more: &[&str]| {
        let mut command = command(&board.board, &[]);
        let args: Vec<_> = command.get_args().map(ToOwned::to_owned).collect();
        assert_eq!(args[0], "shell");
        let mut again = Command::new(command.get_program());
        again.args(["inspect", "power"]).args(&args[1..]).args(more);
        for (key, value) in command.get_envs() {
            match value {
                Some(value) => again.env(key, value),
                None => again.env_remove(key),
            };
        }
        again.current_dir(command.get_current_dir().unwrap());
        command = again;
        run(command)
    };
    let expected = "sleep      deep, when the program asks for it, and wakes every 15 min 0 s
woken by   the time
awake for  calibration, 14 s of 120 s
";
    assert_ends(&inspect(&[]), 0, expected, "");
    let json = text(&inspect(&["--json"]).stdout);
    assert!(json.contains("calibration, 14 s of 120 s"), "{json}");
    // Asleep.
    board.chip().has_none = true;
    let output = inspect(&[]);
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(
        text(&output.stderr).contains("Or the device is asleep"),
        "{output:?}"
    );
}

#[test]
fn it_says_that_there_is_no_shell() {
    for (prints, why) in [
        (&b"hello\n"[..], "has no shell"),
        (b"", "nothing is printed there"),
    ] {
        let mut chip = Chip::new();
        (chip.has_none, chip.prints) = (true, prints);
        let board = Running::new(chip);
        assert_ends(&board.run(&["threads"]), 3, "", why);
    }
}

#[test]
fn a_person_types_with_history_and_tab() {
    let board = Running::new(Chip::new());
    let mut terminal = board.open();
    assert!(
        terminal
            .screen
            .text()
            .contains("lamp 0.3.0, confirmed. Tab")
    );
    terminal.press("upt\t");
    assert!(terminal.screen.text().ends_with("lamp> uptime"));
    terminal.press(ENTER);
    terminal.wait_for("lamp> uptime\n");
    terminal.wait_for("1 min 1 s\n");
    terminal.press("\t");
    let text = terminal.screen.text();
    for part in [
        "crashes                      Shows",
        "priority <thread> <1 to 30>  Changes",
    ] {
        assert!(text.contains(part), "{text}");
    }
    // Back in the history, changed in the middle, and run again.
    terminal.press("priority 1 5\r");
    terminal.wait_for("has priority 5 until");
    terminal.press("draft");
    terminal.press(UP);
    terminal.press("\x1b[D\x1b[D\x7f2");
    assert!(terminal.screen.text().ends_with("lamp> priority 2 5"));
    terminal.press(ENTER);
    terminal.wait_for("lamp> priority 2 5\n");
    terminal.press(UP);
    terminal.press(DOWN);
    assert!(terminal.screen.text().ends_with("lamp>"));
    assert_eq!(board.chip().hardware.changes, 2);

    terminal.press("rubbish\r");
    terminal.wait_for("no such command");
    terminal.press("caf\u{e9}\r");
    terminal.wait_for("only ASCII");
    terminal.press("restart");
    terminal.press(CTRL_C);
    terminal.wait_for("lamp> restart^C\n");
    assert!(board.chip().hardware.restarts.is_empty());
    assert!(terminal.screen.has_colours());
    assert!(!terminal.echoes());
    terminal.press("\x04");
    assert_eq!(terminal.end(), Some(0));
    assert!(terminal.echoes(), "the terminal is as before");
}

/// Several lines at once, as after a paste. Each waits for the one before.
#[test]
fn pasted_lines_run_one_after_the_other() {
    let board = Running::new(Chip::new());
    let mut terminal = board.open();
    terminal.press("priority 1 5\rpriority 2 6\nuptime\rver");
    terminal.wait_for("1 min 1 s");
    terminal.wait_for("lamp> ver");
    let text = terminal.screen.text();
    let place = |part: &str| text.find(part).unwrap_or_else(|| panic!("{part}\n{text}"));
    assert!(place("has priority 5") < place("lamp> priority 2 6"));
    assert!(place("has priority 6") < place("lamp> uptime"));
    assert_eq!(board.chip().hardware.changes, 2);
}

#[test]
fn what_the_program_prints_stays_above_the_line() {
    let mut chip = Chip::new();
    chip.prints = b"";
    let mut board = Running::new(chip);
    let mut terminal = board.open();
    terminal.press("vers");
    board.board.print(b"tick 1\r\ntick");
    terminal.wait_for("tick 1\ntick\nlamp> vers");
    board.board.print(b" 2\n");
    terminal.wait_for("tick 1\ntick 2\nlamp> vers");
    terminal.press("ion\r");
    terminal.wait_for("lamp> version\nlamp 0.3.0, confirmed\n");
    // A line longer than the window.
    board.board.print(&[&b"x".repeat(250)[..], b"\ny"].concat());
    terminal.wait_for(&format!("{}\ny\nlamp>", "x".repeat(50)));
    terminal.resize(24, 30);
    terminal.press("threads threads threads threads");
    let last = terminal.screen.text().lines().last().unwrap().to_owned();
    assert!(
        last.starts_with("lamp> ") && last.ends_with("threads"),
        "{last}"
    );
    assert!(last.len() < 30, "{last}");
}

/// A command prints while the program is in the middle of a line, and both stay whole.
#[test]
fn output_does_not_break_into_a_line_of_the_program() {
    let mut chip = Chip::new();
    chip.prints = b"[half ";
    let board = Running::new(chip);
    let mut terminal = board.open();
    terminal.press("uptime\r");
    terminal.wait_for("\n1 min 1 s\n");
    let text = terminal.screen.text();
    assert!(!text.contains("half 1 min"), "{text}");
}

/// The screen of the tests stops at every code that it does not know, and `auris` uses only a few.
#[test]
fn nothing_from_the_device_steers_the_terminal() {
    let mut chip = Chip::new();
    chip.prints = b"\x1b[2J\x1b[1;1H\x1b]0;evil\x07\x1b[6n\x1b[21t\x1b]52;c;ZXZpbA==\x07\x1bc\x1b[?1049l\x1b[31mred\n";
    let mut board = Running::new(chip);
    let mut terminal = board.open();
    terminal.press("vers");
    let mut number = 1u32;
    for _ in 0..20 {
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            match (number >> 24) as u8 {
                0..30 => b'\x1b',
                30..40 => b'\n',
                byte => byte,
            }
        })
        .take(1500)
        .collect();
        board.board.print(&noise);
    }
    board.board.print(b"\0\n");
    sleep(Duration::from_millis(1100));
    terminal.press("ion\r");
    terminal.wait_for("lamp 0.3.0, confirmed\n");
    let raw = text(&terminal.screen.raw);
    for code in [
        "\x1b]",
        "\x1bc",
        "\x07",
        "\x1b[6n",
        "\x1b[21t",
        "\x1b[1;1H",
        "\x1b[2J",
    ] {
        assert!(!raw.contains(code), "{code:?}");
    }
    assert!(raw.contains("red"));
    // Nothing was typed by the terminal, which would answer to some of these.
    assert_eq!(board.chip().hardware.changes, 0);

    // The same for a script.
    drop(terminal);
    let output = board.run(&["crashes"]);
    assert!(!text(&output.stdout).contains('\x1b'), "{output:?}");
}

#[test]
fn a_person_sees_what_is_missing_or_not_known() {
    let mut chip = Chip::new();
    // Opened, eight commands, then Opened, and the second part of the output.
    chip.to_computer = (11, Lost);
    let board = Running::new(chip);
    let mut terminal = board.open();
    terminal.press("threads\r");
    terminal.wait_for("bytes of the output got lost here ---");
    let next = board.chip().requests + 1;
    board.chip().resets_at = Some((next, true));
    terminal.press("priority 1 5\r");
    terminal.wait_for("nobody knows if this command ran");
    assert_eq!(board.chip().hardware.changes, 1);
    // It goes on by itself.
    terminal.press("restart\r");
    terminal.wait_for("the outputs are off, and the device restarts");
    terminal.press("uptime\r");
    terminal.wait_for("1 min 1 s");
    assert_eq!(board.chip().hardware.restarts, [true]);

    // A device that hangs. Ctrl-C ends the waiting, but not the shell.
    board.chip().has_none = true;
    terminal.press("uptime\r");
    terminal.wait_for("waiting for the device. Ctrl-C");
    terminal.press(CTRL_C);
    terminal.wait_for("the device does not answer, so the command did not run");
    board.chip().has_none = false;
    terminal.press("version\r");
    terminal.wait_for("lamp 0.3.0, confirmed\n");
    terminal.press("\x04");
    assert_eq!(terminal.end(), Some(0));
}

#[test]
fn the_terminal_is_given_back_however_it_ends() {
    let board = Running::new(Chip::new());
    let mut terminal = board.open();
    terminal.press("half");
    terminal.signal(libc::SIGTERM);
    let status = terminal.status();
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGTERM)
    );
    assert!(terminal.echoes());

    let mut command = board.command(&[]);
    command.env("AURIS_TEST_PANIC", "1");
    let mut terminal = Terminal::start(command, 24, 80);
    assert_eq!(terminal.end(), Some(101));
    assert!(terminal.echoes());
    assert!(terminal.screen.text().contains("a test asked for this"));

    // The window closes.
    let start = Instant::now();
    board.open().close();
    assert!(start.elapsed() < Duration::from_secs(15));
}

#[test]
fn an_unplugged_board_ends_it() {
    let board = Running::new(Chip::new());
    let mut terminal = board.open();
    terminal.press("vers");
    drop(board);
    assert_eq!(terminal.end(), Some(3));
    assert!(terminal.screen.text().contains("lost the connection"));
    assert!(terminal.echoes());
}

/// Ctrl-Z, with what somebody has typed already.
#[test]
fn it_can_be_stopped_and_goes_on() {
    let board = Running::new(Chip::new());
    board.board.unlock();
    let mut shell = auris(Path::new("/"));
    let program = std::mem::replace(&mut shell, Command::new("/bin/sh"));
    for (name, value) in program.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    shell
        .env("PATH", "")
        .env_remove("ENV")
        .env("PS1", "ready> ");
    shell.arg("-i");
    let mut run = Terminal::start(shell, 24, 80);
    run.wait_for("ready>");
    let auris = env!("CARGO_BIN_EXE_auris");
    run.press(&format!("'{auris}' shell --port {}\r", board.board.name));
    run.wait_for("Ctrl-D ends\nlamp>");
    run.press("upti");
    run.press("\x1a");
    run.wait_for("lamp> upti\n");
    run.press("echo in the shell\r");
    run.wait_for("\nin the shell\n");
    run.press("fg\r");
    run.press("me\r");
    run.wait_for("lamp> uptime\n");
    run.wait_for("\n1 min 1 s\n");
    run.press("\x04");
    run.press("echo code $?\r");
    run.wait_for("code 0");
}

/// Output that has come before is no sign that the command still runs.
#[test]
fn old_output_does_not_keep_it_waiting() {
    let mut running = None;
    let mut ticks = 0;
    let device = Played::new(move |request| {
        match request {
            Some((number, Request::Open { session })) => return opened(number, session, 3, 0),
            Some((number, _)) => running = Some(number),
            None => ticks += 1,
        }
        match running {
            Some(number) if ticks % 50 == 0 => frame(number, Reply::Output { at: 0, text: b"x" }),
            _ => Vec::new(),
        }
    });
    let output = run(command(&device.board, &["x"]));
    assert_ends(&output, 3, "x\n", "because its answer did not come");
}

/// New output that never ends: a little at a time, and as much as the line takes.
#[test]
fn a_command_for_a_script_has_limits() {
    for (size, why) in [(1, "did not end in 60 seconds"), (113, "more than 1 MiB")] {
        let mut running = None;
        let mut at = 0u16;
        let device = Played::new(move |request| {
            match request {
                Some((number, Request::Open { session })) => return opened(number, session, 3, 0),
                Some((number, _)) => running = Some(number),
                None => {}
            }
            let Some(number) = running else {
                return Vec::new();
            };
            let mut out = Vec::new();
            for _ in 0..size {
                let text = &[b'y'; 113][..size];
                out.extend(frame(number, Reply::Output { at, text }));
                at = at.wrapping_add(size as u16);
            }
            out
        });
        let mut command = command(&device.board, &["x"]);
        if size == 1 {
            command.env("AURIS_TEST_SECONDS", "2");
        }
        let output = run(command);
        assert_eq!(output.status.code(), Some(3), "{size}");
        let said = text(&output.stderr);
        let end = &said[said.len().saturating_sub(300)..];
        assert!(end.contains(why) && end.contains("may still run"), "{end}");
        assert!(output.stdout.starts_with(b"y"), "what came is still shown");
    }
}

/// A person gets to type soon, also if the device names no command, or each one very late.
#[test]
fn a_list_that_does_not_come_holds_up_nobody() {
    for is_late in [false, true] {
        let mut late = None;
        let device = Played::new(move |request| {
            match request {
                Some((number, Request::Open { session })) => {
                    return opened(number, session, 3, 255);
                }
                Some((number, Request::List { command })) if is_late => {
                    late = Some((Instant::now(), number, command));
                }
                Some((number, Request::Run { .. })) => {
                    let (length, problem) = (0, None);
                    return frame(number, Reply::Ended { length, problem });
                }
                _ => {}
            }
            match late {
                Some((since, number, command)) if since.elapsed().as_millis() > 700 => {
                    late = None;
                    listed(number, &format!("command-{command}"))
                }
                _ => Vec::new(),
            }
        });
        let start = Instant::now();
        let mut terminal = Terminal::start(command(&device.board, &[]), 24, 100);
        terminal.wait_for("Asking the device");
        terminal.wait_for("did not name all its commands");
        terminal.wait_for("Ctrl-D ends\nlamp>");
        assert!(start.elapsed() < Duration::from_secs(15));
        terminal.press("com\t");
        let text = terminal.screen.text();
        assert_eq!(text.ends_with("lamp> command-"), is_late, "{text}");
        terminal.press("\x15\x04");
        assert_eq!(terminal.end(), Some(0));
    }
}

/// The new program may have other commands, so Tab must not offer the old ones.
#[test]
fn another_version_is_asked_for_its_commands() {
    let mut is_new = false;
    let device = Played::new(move |request| match request {
        Some((number, Request::Open { session })) if is_new => opened(number, session, 4, 2),
        Some((number, Request::Open { session })) => opened(number, session, 3, 1),
        Some((number, Request::List { command })) => {
            let names = if is_new {
                ["alpha", "beta"]
            } else {
                ["cmd", ""]
            };
            listed(number, names[usize::from(command)])
        }
        Some((number, Request::Run { .. })) => {
            is_new = true;
            let (length, problem) = (0, None);
            frame(number, Reply::Ended { length, problem })
        }
        None => Vec::new(),
    });
    let mut terminal = Terminal::start(command(&device.board, &[]), 24, 100);
    terminal.wait_for("Ctrl-D ends\nlamp>");
    terminal.press("c\t");
    assert!(terminal.screen.text().ends_with("lamp> cmd"));
    terminal.press(ENTER);
    // The next line is typed while it still asks for the list.
    terminal.press("cmd\ra\t");
    terminal.wait_for("--- lamp 0.4.0, confirmed runs now ---");
    terminal.wait_for("\nlamp> alpha");
    terminal.press("\x15c\t");
    let text = terminal.screen.text();
    assert!(text.ends_with("lamp> c"), "{text}");
}

#[test]
fn an_unplugged_board_loses_no_output() {
    let device = Played::new(|request| match request {
        Some((number, Request::Open { session })) => opened(number, session, 3, 0),
        Some((number, _)) => frame(
            number,
            Reply::Output {
                at: 0,
                text: b"half",
            },
        ),
        None => Vec::new(),
    });
    let mut terminal = Terminal::start(command(&device.board, &[]), 24, 100);
    terminal.wait_for("Ctrl-D ends\nlamp>");
    terminal.press("x\r");
    device.wait_for_requests(3);
    terminal.press("");
    drop(device);
    assert_eq!(terminal.end(), Some(3));
    let text = terminal.screen.text();
    assert!(text.contains("\nhalf\n"), "{text}");
    assert!(text.contains("Check the cable. Nobody knows"), "{text}");
}

/// As when Ctrl-C ends any other program. After the command was sent, it matters more that nobody knows.
#[test]
fn ctrl_c_has_an_exit_code_of_its_own() {
    for (answers, args, code, why) in [
        (
            false,
            &["x"][..],
            130,
            "stopped by Ctrl-C, and no command ran",
        ),
        (false, &[], 130, "stopped by Ctrl-C, and no command ran"),
        (true, &["x"], 3, "nobody knows if this command ran"),
    ] {
        let device = Played::new(move |request| match request {
            Some((number, Request::Open { session })) if answers => opened(number, session, 3, 0),
            _ => Vec::new(),
        });
        let mut terminal = Terminal::start(command(&device.board, args), 24, 100);
        device.wait_for_requests(1 + usize::from(answers));
        terminal.press(CTRL_C);
        assert_eq!(terminal.end(), Some(code), "{args:?}");
        let text = terminal.screen.text();
        assert!(text.contains(why), "{text}");
    }
}
