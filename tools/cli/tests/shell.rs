//! `auris shell`, with the shell that the device runs on the other end of a pseudo terminal. Only the
//! chip below it is simulated.
#![cfg(unix)]

mod common;

use std::{
    any::Any,
    fmt::Write as _,
    fs::{self, File},
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle, sleep},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use auris_clock::{Answer, Change, Clock, Moment, Reading, Source, Utc, What};
use auris_crash::{Kind, Record, Text};
use auris_link::{Reader, Receiver, encode, room};
use auris_names::{Entry, Tree};
use auris_shell::{
    Activity, App, Arguments, BUFFER, Commands, Device, Groups, Guard, MAX_FRAME, NotChanged,
    Reply, Request, SIGNED_BUFFER, Shell, SignedShell, Sleep, State, Thread,
    tree::{self, Facts, Key, Look},
};
use common::{Board, CTRL_C, DOWN, ENTER, MAKING, Terminal, UP, auris};
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};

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

const NONE: &Commands = &Commands::new(&[]);

/// Two apps with a command of the same name.
const APPS: &Commands = &Commands::new(&[
    &App::new(
        "lights",
        &[
            auris_shell::Command::new("level", "<percent>", "Sets the brightness", |cx, a| {
                level(cx, "lights", a)
            }),
            // Says nothing for this many seconds.
            auris_shell::Command::new("wait", "<seconds>", "Waits", |_, mut a| {
                let seconds = a.take::<u8>()?;
                let out = a.end()?;
                sleep(Duration::from_secs(seconds.into()));
                Some(writeln!(out, "waited {seconds} s").map_err(Into::into))
            }),
        ],
    ),
    &App::new(
        "heater",
        &[auris_shell::Command::new(
            "level",
            "<degrees>",
            "Sets the temperature",
            |cx, a| level(cx, "heater", a),
        )],
    ),
]);

/// The tree of names, with the texts of `auris::tree!`. Beside it, a command that takes any text.
const TREE: &Commands = &Commands::new(&[&App::whole_program(&[
    auris_shell::Command::new(
        "ls",
        "<folder>",
        "Lists a folder, such as / or /sys",
        |_, a| look(Look::Ls, a),
    ),
    auris_shell::Command::new(
        "cat",
        "<path>",
        "Shows a value or a file, such as /sys/uptime",
        |_, a| look(Look::Cat, a),
    ),
    auris_shell::Command::new("stat", "<path>", "Says what has this name", |_, a| {
        look(Look::Stat, a)
    }),
    auris_shell::Command::new("say", "<text>", "Says it", |_, mut a| {
        let text = a.take::<&str>()?;
        let out = a.end()?;
        Some(writeln!(out, "it says {text}").map_err(Into::into))
    }),
])]);

fn look(how: Look, mut arguments: Arguments) -> Option<auris_shell::Result> {
    static NAMES: Tree<Key> = Tree::new(&[
        Entry::new("boot", tree::BOOT),
        Entry::new("proc", tree::PROC),
        Entry::new("sys", tree::SYS),
    ]);
    let path = arguments.take::<&str>()?;
    let out = arguments.end()?;
    let mut hardware = Chip::new().hardware;
    Some(tree::look(how, &NAMES, &mut hardware, path, out).map(|_| ()))
}

impl Facts for Hardware {
    fn layout(&mut self) -> &'static str {
        "micro"
    }

    fn slot(&mut self) -> Option<char> {
        Some('a')
    }

    fn reset(&mut self) -> &'static str {
        "power"
    }
}

fn level(cx: &dyn Any, app: &str, mut arguments: Arguments) -> Option<auris_shell::Result> {
    let value = arguments.take::<u8>()?;
    let out = arguments.end()?;
    let levels = cx.downcast_ref::<Levels>().unwrap();
    let line = format!("{app} at {value}");
    let _ = writeln!(out, "{line}");
    levels.lock().unwrap().push(line);
    Some(Ok(()))
}

/// What the commands of the apps have set.
type Levels = Mutex<Vec<String>>;

/// What the commands reach.
struct Hardware {
    state: State,
    /// How often `priority` changed something.
    changes: usize,
    outputs_on: bool,
    /// Whether the outputs were off at each restart.
    restarts: Vec<bool>,
    /// Microseconds since the start.
    now: u64,
    /// The public keys of the shell, with their IDs.
    keys: Vec<(u32, Vec<u8>)>,
    /// Counts up, so that each session gets others. None is a chip without a noise source.
    random: Option<u8>,
    checks: usize,
    clock: Clock,
}

impl Guard for Hardware {
    fn random(&mut self) -> Option<[u8; 32]> {
        let number = self.random.as_mut()?;
        *number += 1;
        Some([*number; 32])
    }

    fn address(&mut self) -> [u8; 6] {
        [2, 0, 0, 0, 0, 1]
    }

    fn is_signed(&mut self, key: u32, message: &[u8], signature: &[u8; 64]) -> bool {
        self.checks += 1;
        let Some((_, key)) = self.keys.iter().find(|(id, _)| *id == key) else {
            return false;
        };
        let key = VerifyingKey::from_sec1_bytes(key).unwrap();
        let signature = Signature::from_slice(signature).unwrap();
        key.verify(message, &signature).is_ok()
    }

    fn rest(&mut self) {}
}

impl Device for Hardware {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        Some(([0, 3, 0], self.state))
    }

    fn uptime(&mut self) -> u64 {
        self.now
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

    fn set_time(&mut self, millis: u64, out: &mut dyn std::fmt::Write) -> auris_shell::Result {
        let at = Moment {
            since_start: self.now,
            slept: 0,
        };
        let before = self.clock.now(at);
        let reading = Reading {
            utc: Utc::from_millis(millis),
            taken: self.now,
            within_ms: 1500,
            source: Source::Computer,
        };
        let what = match self.clock.offer(reading, at) {
            Ok(Change::First) => What::First,
            Ok(Change::Corrected) => What::Corrected,
            Ok(Change::Kept) => What::Kept,
            Ok(Change::Jumped(_)) => What::Jumped,
            Err(_) => return Err(auris_clock::REFUSED.into()),
        };
        let answer = Answer {
            what,
            before,
            now: self.clock.now(at),
            within_ms: 1500,
        };
        Ok(writeln!(out, "{answer}")?)
    }
}

struct Chip {
    hardware: Hardware,
    levels: Levels,
    line: Reader<BUFFER>,
    commands: &'static Commands,
    shell: Shell,
    /// The shell of a release, in place of the other one.
    signed: Option<(SignedShell, Reader<SIGNED_BUFFER>)>,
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
    /// Somebody between the two keeps each frame with a signed command, so it does not reach the device.
    keeps: Option<Keeps>,
    kept: Vec<Vec<u8>>,
}

/// What else that somebody does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Keeps {
    /// Everything else goes through.
    Commands,
    /// Nothing behind the first command goes through.
    AllBehind,
    /// The computer hears that the device refused the signature.
    AndRefuses,
}

impl Chip {
    fn new() -> Self {
        Self {
            hardware: Hardware {
                state: State::Confirmed,
                changes: 0,
                outputs_on: true,
                restarts: Vec::new(),
                now: 61_000_000,
                keys: Vec::new(),
                random: Some(0),
                checks: 0,
                clock: Clock::UNKNOWN,
            },
            levels: Levels::default(),
            line: Reader::new(),
            commands: NONE,
            shell: Shell::new("lamp", NONE),
            signed: None,
            has_none: false,
            requests: 0,
            replies: 0,
            to_device: (0, Arrives),
            to_computer: (0, Arrives),
            late: [None, None],
            resets_at: None,
            mute_from: usize::MAX,
            prints: b"the program prints this\n",
            keeps: None,
            kept: Vec::new(),
        }
    }

    fn with_apps() -> Self {
        Self {
            commands: APPS,
            shell: Shell::new("lamp", APPS),
            ..Self::new()
        }
    }

    fn with_tree() -> Self {
        Self {
            commands: TREE,
            shell: Shell::new("lamp", TREE),
            // So that an answer is right below its line.
            prints: b"",
            ..Self::new()
        }
    }

    /// A release that takes the key of [`signer`].
    fn release() -> Self {
        let mut chip = Self::with_apps();
        chip.hardware.keys = vec![(2, signer().1.clone())];
        chip.signed = Some(Self::signed(APPS));
        chip
    }

    /// The same with a clock.
    fn release_with_clock() -> Self {
        let mut chip = Self::release();
        let shell = SignedShell::new("lamp", Groups::LOOK_AND_TIME, NONE);
        chip.signed = Some((shell, Reader::new()));
        chip
    }

    fn signed(commands: &'static Commands) -> (SignedShell, Reader<SIGNED_BUFFER>) {
        let shell = SignedShell::new("lamp", Groups::LOOK_AND_CONTROL, commands);
        (shell, Reader::new())
    }

    fn reset(&mut self) {
        if let Some(signed) = &mut self.signed {
            *signed = Self::signed(self.commands);
        }
        self.line = Reader::new();
        self.shell = Shell::new("lamp", self.commands);
    }

    /// Takes one frame from the computer. What the chip sends goes out at once, as on a real line.
    fn take(&mut self, frame: &[u8], out: &mut dyn FnMut(&[u8])) {
        const RESET: &[u8] = b"ets Jul 29 2019\r\nstarting\n";
        let number = self.requests;
        self.requests += 1;
        if self.has_none {
            return out(self.prints);
        }
        if let Some(how) = self.keeps {
            let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
            let (end, rest) = frame.split_last().unwrap();
            rest.iter().for_each(|&byte| _ = receiver.take(byte));
            let request = receiver.take(*end).unwrap();
            let is_command = matches!(
                Request::read_signed(&request),
                Some(Request::SignedRun { .. })
            );
            if is_command || how == Keeps::AllBehind && !self.kept.is_empty() {
                self.kept.push(frame.to_vec());
                if how == Keeps::AndRefuses {
                    let refused = Reply::Refused(auris_shell::Refusal::Signature);
                    out(&self::frame(request.number, refused));
                }
                return;
            }
        }
        if self.resets_at == Some((number, false)) {
            self.reset();
            return out(RESET);
        }
        let resets_after = self.resets_at == Some((number, true));
        let is_mute = number >= self.mute_from;
        let (at, fate) = self.to_device;
        let fate = if at == number { fate } else { Arrives };
        for byte in bend(frame, fate, &mut self.late[0]) {
            let (input, signed) = match &mut self.signed {
                Some((shell, line)) => (line.take(byte), Some(shell)),
                None => (self.line.take(byte), None),
            };
            let Some(input) = input else {
                continue;
            };
            let before = self.hardware.restarts.len();
            let mut send = |reply: &[u8]| {
                let (at, fate) = self.to_computer;
                let fate = match () {
                    () if is_mute => Lost,
                    () if at == self.replies => fate,
                    () => Arrives,
                };
                self.replies += 1;
                let reply = bend(reply, fate, &mut self.late[1]);
                if !resets_after {
                    out(&[self.prints, &reply].concat());
                }
            };
            let (cx, hardware) = (&self.levels, &mut self.hardware);
            match signed {
                Some(shell) => shell.take(&input, cx, hardware, &mut send),
                None => self.shell.take(&input, cx, hardware, &mut send),
            }
            out(self.prints);
            if self.hardware.restarts.len() > before {
                self.reset();
            }
        }
        if resets_after {
            self.reset();
            out(RESET);
        }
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

/// The home folder with the key for the shell of `lamp`, and the public half of that key. `auris ota key`
/// makes it, as a person would.
fn signer() -> &'static (PathBuf, Vec<u8>) {
    static MADE: OnceLock<(PathBuf, Vec<u8>)> = OnceLock::new();
    MADE.get_or_init(|| {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("shell-keys");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        for (name, id) in [
            ("lamp-shell", "2"),
            ("foreign", "2"),
            ("other-id", "3"),
            ("lamp", "1"),
        ] {
            let mut command = auris(&folder);
            command.env("AURIS_HOME", folder.join("home"));
            command.args(["ota", "key", name, "--id", id]);
            let output = run(command);
            assert_eq!(output.status.code(), Some(0), "{output:?}");
        }
        let public = fs::read(folder.join("lamp-shell.pub")).unwrap();
        (folder.join("home"), public)
    })
}

fn command(board: &Board, args: &[&str]) -> Command {
    board.unlock();
    let mut command = auris(Path::new("/"));
    command.env("AURIS_HOME", &signer().0);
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
                chip.lock().unwrap().take(&frame, &mut |out| {
                    let _ = line.write_all(out);
                });
                frame.clear();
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
        (&["--timeout", "5"], "--timeout needs a command"),
        (&["threads", "--timeout", "0"], "from 1 to 86400"),
        (&["threads", "--timeout", "1.5"], "from 1 to 86400"),
        (&["threads", "--app", "my lights"], "has no space"),
        (&["threads", "--app", &long], "at most 120"),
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
    // Open and Run, then two more that are asked again. And Opened, Started, Output and Ended.
    let places = [(true, 3), (false, 5)].map(|(to_device, count)| {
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
        assert!(whole || (!to_device && at == 2), "{case:?}");
    });
}

/// The device restarts after the command. If its answer was spoiled, nobody asks for another restart.
#[test]
fn a_restart_happens_once() {
    let mut cases = vec![(0, Arrives)];
    cases.extend((0..4).flat_map(|at| FATES.map(|fate| (at, fate))));
    all(cases.len(), |number| {
        let (at, fate) = cases[number];
        let mut chip = Chip::new();
        chip.to_computer = (at, fate);
        let board = Running::new(chip);
        let output = board.run(&["restart"]);
        assert_eq!(board.chip().hardware.restarts, [true], "{at}, {fate:?}");
        let known = at != 3 || fate == Doubled;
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
fn inspect_tasks_asks_for_the_threads() {
    let board = Running::new(Chip::new());
    let output = inspect(&board, &["tasks"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(text(&output.stdout).lines().count(), 10, "{output:?}");
    // The stand-in counts no time, as a program without the feature.
    assert!(
        text(&output.stderr).contains("add \"task-times\" to the features"),
        "{output:?}"
    );
    let output = inspect(&board, &["tasks", "--json"]);
    assert!(
        text(&output.stdout).contains("MOST STACK USED"),
        "{output:?}"
    );
}

/// `auris inspect` on this board.
fn inspect(board: &Running, more: &[&str]) -> std::process::Output {
    let command = command(&board.board, &[]);
    let args: Vec<_> = command.get_args().map(ToOwned::to_owned).collect();
    assert_eq!(args[0], "shell");
    let mut again = Command::new(command.get_program());
    again.arg("inspect").args(more).args(&args[1..]);
    for (key, value) in command.get_envs() {
        match value {
            Some(value) => again.env(key, value),
            None => again.env_remove(key),
        };
    }
    again.current_dir(command.get_current_dir().unwrap());
    run(again)
}

#[test]
fn inspect_power_asks_the_device() {
    let board = Running::new(Chip::new());
    let power = |more: &[&str]| inspect(&board, &[&["power"], more].concat());
    let expected = "sleep      deep, when the program asks for it, and wakes every 15 min 0 s
woken by   the time
awake for  calibration, 14 s of 120 s
";
    assert_ends(&power(&[]), 0, expected, "");
    let json = text(&power(&["--json"]).stdout);
    assert!(json.contains("calibration, 14 s of 120 s"), "{json}");
    // Asleep.
    board.chip().has_none = true;
    let output = power(&[]);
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
        (b"hello\n", "`release = \"off\"` under `[services.shell]`"),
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

#[test]
fn a_person_moves_through_the_tree() {
    let board = Running::new(Chip::with_tree());
    let mut terminal = board.open();
    terminal.press("pwd\r");
    terminal.wait_for("lamp> pwd\n/\n");
    // Each waits for the one before, also for the answer to `cd`.
    terminal.press("cd sys\rcat uptime\rcd ../proc/3\rcat priority\rpwd\r");
    terminal.wait_for("lamp> cd sys\nlamp /sys> cat uptime\n");
    terminal.wait_for("1 min 1 s\n");
    terminal.wait_for("lamp /proc/3> cat priority\n");
    terminal.wait_for("lamp /proc/3> pwd\n/proc/3\n");
    // It stays where it was.
    for (line, problem) in [
        ("cd nowhere", "nothing has this name"),
        ("cd name", "this is no folder"),
        ("cd a b", "cd takes one folder"),
        ("cd caf\u{e9}", "only ASCII"),
        ("pwd x", "does not take these arguments"),
    ] {
        terminal.press(&format!("{line}\r"));
        terminal.wait_for(problem);
        terminal.wait_for("\nlamp /proc/3>");
        assert!(
            terminal.screen.text().ends_with("\nlamp /proc/3>"),
            "{line}"
        );
    }
    terminal.press("\x0csay ../sys\r");
    terminal.wait_for("it says ../sys\n");
    // What the device answers to `cd` and Tab is not shown.
    terminal.press("\x0ccd\rcat sy\t");
    terminal.wait_for("lamp> cat sys/");
    terminal.press("\t");
    terminal.wait_for("reset  uptime  version\n");
    terminal.press("u\t");
    terminal.wait_for("lamp> cat sys/uptime");
    terminal.press("\r");
    terminal.wait_for("1 min 1 s\n");
    let text = terminal.screen.text();
    assert!(!text.contains("folder"), "{text}");
    terminal.press("\x04");
    assert_eq!(terminal.end(), Some(0));
}

/// The threads get new numbers, so the folder of one may be that of another.
#[test]
fn a_restart_goes_back_to_the_root() {
    for is_after in [false, true] {
        let board = Running::new(Chip::with_tree());
        let mut terminal = board.open();
        terminal.press("cd /proc/3\r");
        terminal.wait_for("lamp /proc/3>");
        let mut chip = board.chip();
        // At the next frame.
        chip.resets_at = Some((chip.requests, is_after));
        drop(chip);
        terminal.press("uptime\r");
        terminal.wait_for("1 min 1 s\n");
        terminal.wait_for("\nlamp>");
        assert!(terminal.screen.text().ends_with("\nlamp>"));
    }
}

/// The owner signs the whole path, and the device runs just that.
#[test]
fn a_release_gets_the_whole_path() {
    let mut chip = Chip::with_tree();
    chip.hardware.keys = vec![(2, signer().1.clone())];
    chip.signed = Some(Chip::signed(TREE));
    let board = Running::new(chip);
    let mut terminal = board.open();
    terminal.press("cd /sys\rcat version\r");
    terminal.wait_for("lamp /sys> cat version\n0.3.0\n");
    // One to sign in, and one for each command.
    assert_eq!(board.chip().hardware.checks, 3);
}

/// Without the tree, the device gets the line as it is.
#[test]
fn a_program_without_the_tree_has_no_cd() {
    let board = Running::new(Chip::with_apps());
    let mut terminal = board.open();
    terminal.press("cd /sys\r");
    terminal.wait_for("no such command");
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

/// While the port gets its speed, a frame can lose its zero bytes. This one was seen on an ESP32.
#[test]
fn nobody_sees_what_was_damaged_while_the_cable_was_opened() {
    let mut chip = Chip::new();
    chip.prints = b"";
    let mut board = Running::new(chip);
    board.board.print(b"j\xe9)");
    let mut terminal = board.open();
    board.board.print(b"tick 1\n");
    terminal.wait_for("\ntick 1\nlamp>");
    let text = terminal.screen.text();
    assert!(!text.contains("j"), "{text}");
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
    // Opened, eight commands, then Opened, Started, and the second part of the output.
    chip.to_computer = (12, Lost);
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
    for (size, args, why) in [
        (1, &["x", "--timeout", "2"][..], "did not end in 2 seconds"),
        (113, &["x"], "more than 1 MiB"),
        (113, &["x", "--timeout", "61"], "more than 2 MiB"),
    ] {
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
        let output = run(command(&device.board, args));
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
        // An open shell gets nothing that is signed.
        Some((_, Request::SignIn { .. } | Request::SignedRun { .. })) => unreachable!(),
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

#[test]
fn each_app_runs_its_own_command() {
    let board = Running::new(Chip::with_apps());
    assert_ends(&board.run(&["lights level 40"]), 0, "lights at 40\n", "");
    assert_ends(&board.run(&["heater level 60"]), 0, "heater at 60\n", "");
    let only = |app, line| board.run(&["--app", app, line]);
    assert_ends(&only("lights", "level 41"), 0, "lights at 41\n", "");
    assert_ends(&only("heater", " level  61 "), 0, "heater at 61\n", "");
    let expected = [
        "lights at 40",
        "heater at 60",
        "lights at 41",
        "heater at 61",
    ];
    assert_eq!(*board.chip().levels.lock().unwrap(), expected);

    let help = text(&board.run(&["help"]).stdout);
    for part in [
        "\nlights level <percent>       Sets the brightness\n",
        "\nheater level <degrees>       Sets the temperature\n",
    ] {
        assert!(help.contains(part), "{help}");
    }
    let heater = "level <degrees>              Sets the temperature\n";
    assert_ends(&only("heater", "help"), 0, heater, "");
    assert_ends(&only("lights", "level x"), 2, "", "does not take these");
    // Nothing else is there, so nobody restarts the device by a mistake.
    let output = only("lights", "restart");
    assert_ends(&output, 2, "", "there are only the commands of the app");
    assert_ends(&only("fan", "level 1"), 2, "", "has no app `fan`");
    assert_ends(&only("fan", "help"), 2, "", "has no app `fan`");
    assert_ends(&board.run(&["level 1"]), 2, "", "no such command");
    assert_eq!(board.chip().levels.lock().unwrap().len(), 4);
    assert!(board.chip().hardware.restarts.is_empty());
}

#[test]
fn a_person_sees_only_one_app() {
    let mut chip = Chip::with_apps();
    chip.prints = b"";
    let mut board = Running::new(chip);
    let mut terminal = Terminal::start(board.command(&["--app", "lights"]), 24, 100);
    terminal.wait_for("confirmed. Only the app lights. Tab");
    terminal.wait_for("\nlamp lights>");
    terminal.press("\t");
    terminal.wait_for("level <percent>              Sets the brightness\n");
    let seen = terminal.screen.text();
    assert!(
        seen.contains("help                         Lists the"),
        "{seen}"
    );
    assert!(
        !seen.contains("degrees") && !seen.contains("restart"),
        "{seen}"
    );
    terminal.press("l\t40\r");
    terminal.wait_for("lamp lights> level 40\nlights at 40\n");

    board.board.print(b"heater: warm\nlights: dark\ntick\nheat");
    board.board.print(b"er: hot\nlights: bri");
    terminal.wait_for("lights: dark\nlights: bri\nlamp lights>");
    board.board.print(b"ght\n");
    terminal.wait_for("lights: bright\n");
    let seen = terminal.screen.text();
    assert!(!seen.contains("warm") && !seen.contains("hot"), "{seen}");
    assert!(!seen.contains("tick"), "{seen}");
    // What happens to the whole device is there.
    board
        .board
        .print(b"\npanic at src/heater.rs:7: too hot\nstack: 1 2 3\n");
    terminal.wait_for("panic at src/heater.rs:7: too hot\nstack: 1 2 3\n");

    terminal.press("restart\r");
    terminal.wait_for("the device has no app `lights`, or that app has no such command");
    terminal.press("help\r");
    terminal.wait_for("lamp lights> help\nlevel <percent>");
    terminal.press("\x04");
    assert_eq!(terminal.end(), Some(0));

    // Without the option, everything is there.
    let mut terminal = board.open();
    terminal.press("heat\t");
    assert!(terminal.screen.text().ends_with("lamp> heater level"));
    terminal.press("7\r");
    terminal.wait_for("heater at 7\n");
    board.board.print(b"heater: warm\ntick\n");
    terminal.wait_for("heater: warm\ntick\n");
}

#[test]
fn an_app_that_is_not_there_is_named() {
    for (chip, why) in [
        (Chip::with_apps(), "no app `fan`. It has lights, heater"),
        (Chip::new(), "no app `fan`, and no other app"),
    ] {
        let board = Running::new(chip);
        let mut terminal = Terminal::start(board.command(&["--app", "fan"]), 24, 100);
        assert_eq!(terminal.end(), Some(2));
        let text = terminal.screen.text();
        assert!(text.contains(why), "{text}");
    }
}

/// Longer than `auris` asks a device that says nothing at all.
#[test]
fn a_command_may_take_long() {
    let board = Running::new(Chip::with_apps());
    let output = board.run(&["lights wait 20"]);
    assert_ends(&output, 0, "waited 20 s\n", "");
    let start = Instant::now();
    let output = board.run(&["lights wait 6", "--timeout", "2"]);
    assert_ends(&output, 3, "", "did not end in 2 seconds");
    assert!(start.elapsed() < Duration::from_secs(6));
}

#[test]
fn nobody_has_to_wait_for_a_command() {
    let board = Running::new(Chip::with_apps());
    let mut terminal = board.open();
    terminal.press("lights wait 25\r");
    terminal.wait_for("the command runs. Ctrl-C stops waiting");
    terminal.press(CTRL_C);
    terminal.wait_for("nobody waits for its end now. It may still run");
    terminal.press("uptime\r");
    terminal.wait_for("Perhaps the earlier one still runs");
    sleep(Duration::from_secs(17));
    terminal.press("uptime\r");
    terminal.wait_for("1 min 1 s\n");
}

/// It has started, and then the device restarts.
#[test]
fn a_restart_in_the_middle_of_a_command_is_no_success() {
    let mut started = false;
    let device = Played::new(move |request| match request {
        Some((number, Request::Open { session })) => opened(number, session, 3, 0),
        Some((number, Request::Run { .. })) if started => {
            frame(number, Reply::Refused(auris_shell::Refusal::NoSession))
        }
        Some((number, _)) => {
            started = true;
            frame(number, Reply::Started)
        }
        None => Vec::new(),
    });
    let output = run(command(&device.board, &["x"]));
    assert_ends(&output, 3, "", "nobody knows if it ended");
}

fn time_set(board: &Running, args: &[&str]) -> Output {
    board.board.unlock();
    let mut command = auris(Path::new("/"));
    command.env("AURIS_HOME", &signer().0).env("PATH", "");
    command.args(["time", "set", "--port", &board.board.name]);
    command.args(args);
    run(command)
}

/// `auris time set` sees by itself that this shell wants a signature, and signs as `auris shell` does.
#[test]
fn the_owner_of_a_release_sets_its_time() {
    let board = Running::new(Chip::release_with_clock());
    let time = |board: &Running| {
        let at = Moment {
            since_start: board.chip().hardware.now,
            slept: 0,
        };
        let clock = board.chip().hardware.clock;
        clock.now(at).map(|utc| utc.as_millis())
    };
    let foreign = signer().0.join("keys/foreign.key").display().to_string();
    let output = time_set(&board, &["--key", &foreign]);
    assert_ends(&output, 1, "", "does not take this key for its shell");
    let output = time_set(&board, &["--key", "/nobody.key"]);
    assert_ends(&output, 1, "", "cannot read the private key");
    assert_eq!(time(&board), None);

    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let output = time_set(&board, &["--json"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let after = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    assert_eq!(json["what"], "first", "{json}");
    assert_eq!(json["within_ms"], 1500, "{json}");
    assert!(json["before_ms"].is_null(), "{json}");
    let set = json["now_ms"].as_u64().unwrap();
    assert!((since.as_millis()..=after.as_millis()).contains(&set.into()));
    assert_eq!(time(&board), Some(set));
    let output = time_set(&board, &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let kept = text(&output.stdout);
    assert!(kept.starts_with("The device already has the right time, 20"));
    // 1.5 s, and never less than that.
    assert!(kept.ends_with(". It is right within 2 s\n"), "{kept}");
    // Whatever was signed is over once `auris` has ended.
    let before = board.chip().requests;
    let output = board.run(&["time 1"]);
    let refused = "the clock takes no time before 2026 or after 2099";
    assert_ends(&output, 1, "", refused);
    assert_eq!(board.chip().requests, before + 4);
    assert_eq!(time(&board), Some(set));
}

#[test]
fn a_release_without_a_clock_or_a_shell_gets_no_time() {
    let board = Running::new(Chip::release());
    let output = time_set(&board, &[]);
    assert_ends(&output, 1, "", "has no clock. It needs [services.clock]");
    let mut chip = Chip::release();
    chip.has_none = true;
    let output = time_set(&Running::new(chip), &[]);
    assert_ends(&output, 3, "", "no clock answers on");
}

/// The time is set once, and `auris` says so, or that nobody knows.
#[test]
fn the_time_is_set_whatever_happens_to_a_frame() {
    let cases: Vec<_> = (0..8).flat_map(|at| FATES.map(|fate| (at, fate))).collect();
    all(cases.len(), |number| {
        let (at, fate) = cases[number];
        for to_device in [true, false] {
            let mut chip = Chip::release_with_clock();
            if to_device {
                chip.to_device = (at, fate);
            } else {
                chip.to_computer = (at, fate);
            }
            let board = Running::new(chip);
            let output = time_set(&board, &[]);
            let was_lost = text(&output.stderr).contains("its answer got lost");
            assert!(
                output.status.success() || was_lost && !to_device,
                "{at} {fate:?} {to_device}: {output:?}"
            );
            assert!(board.chip().hardware.clock.is_known());
        }
    });
}

/// The key has the name of the program, and `auris` finds it by that.
#[test]
fn a_release_runs_what_its_owner_signs() {
    let board = Running::new(Chip::release());
    let changed = "worker has priority 5 until the next restart\n";
    assert_ends(&board.run(&["priority 1 5"]), 0, changed, "");
    assert_ends(&board.run(&["lights level 30"]), 0, "lights at 30\n", "");
    assert_eq!(*board.chip().levels.lock().unwrap(), ["lights at 30"]);
    assert_eq!(text(&board.run(&["threads"]).stdout).lines().count(), 10);
    assert_ends(&board.run(&["rubbish"]), 2, "", "no such command");
    assert_ends(&board.run(&["uptime 1"]), 2, "", "does not take these");
    assert_ends(
        &board.run(&["priority 0 5"]),
        1,
        "",
        "belongs to the system",
    );
    let restarts = "the outputs are off, and the device restarts\n";
    assert_ends(&board.run(&["restart"]), 0, restarts, "");
    let chip = board.chip();
    assert_eq!(chip.hardware.changes, 1);
    assert_eq!(chip.hardware.restarts, [true]);
}

/// As for the open shell, and here signing in can go wrong as well.
#[test]
fn a_signed_command_runs_once_whatever_happens_to_a_frame() {
    // Open, Sign in and Run, then two more that are asked again. And their answers.
    let places = [(true, 4), (false, 6)].map(|(to_device, count)| {
        (0..count).flat_map(move |at| FATES.map(|fate| (to_device, at, fate)))
    });
    let cases: Vec<_> = places.into_iter().flatten().collect();
    all(cases.len(), |number| {
        let case = cases[number];
        let (to_device, at, fate) = case;
        let mut chip = Chip::release();
        if to_device {
            chip.to_device = (at, fate);
        } else {
            chip.to_computer = (at, fate);
        }
        let board = Running::new(chip);
        let output = board.run(&["priority 1 5"]);
        assert_eq!(output.status.code(), Some(0), "{case:?}: {output:?}");
        let chip = board.chip();
        assert_eq!(chip.hardware.changes, 1, "{case:?}");
        // One to sign in, and one for the command. What comes twice costs no other.
        assert_eq!(chip.hardware.checks, 2, "{case:?}");
        let whole = text(&output.stdout) == "worker has priority 5 until the next restart\n";
        let said = text(&output.stderr).contains("bytes of the output got lost here");
        assert!(whole != said, "{case:?}: {output:?}");
        assert!(whole || (!to_device && at == 3), "{case:?}");
    });
}

/// Somebody between the device and the computer keeps a signed command, and sends it once `auris` is gone.
#[test]
fn a_command_that_somebody_keeps_runs_nothing_later() {
    let cases = [Keeps::Commands, Keeps::AllBehind, Keeps::AndRefuses];
    all(cases.len(), |number| {
        let how = cases[number];
        let mut chip = Chip::release();
        chip.keeps = Some(how);
        let board = Running::new(chip);
        let output = board.run(&["priority 1 5"]);
        // It may still run, as far as the computer can know.
        let why = match how {
            Keeps::AndRefuses => "did not take the signature of this command",
            _ => "nobody knows if this command ran",
        };
        assert_ends(&output, 3, "", why);
        let chip = &mut *board.chip();
        chip.keeps = None;
        if how == Keeps::AllBehind {
            // The device did not hear that `auris` is gone. Its own clock ends the session.
            chip.hardware.now += auris_shell::LONGEST_SESSION + 1;
        }
        let kept = std::mem::take(&mut chip.kept);
        assert!(!kept.is_empty(), "{how:?}");
        for frame in kept {
            chip.take(&frame, &mut |_| ());
        }
        assert_eq!(chip.hardware.changes, 0, "{how:?}");
    });
}

/// So the session of a command is over once `auris` has ended, also if the command worked.
#[test]
fn a_session_does_not_outlive_auris() {
    let board = Running::new(Chip::release());
    let output = board.run(&["priority 1 5"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    // Open, Sign in and Run, and then the end.
    assert_eq!(board.chip().requests, 4);
    let mut terminal = board.open();
    terminal.press("priority 1 6\r");
    terminal.wait_for("has priority 6 until");
    let before = board.chip().requests;
    terminal.press("\x04");
    assert_eq!(terminal.end(), Some(0));
    assert_eq!(board.chip().requests, before + 1);
    // Nobody signs in to an open shell, so there is nothing to end.
    let board = Running::new(Chip::new());
    board.run(&["priority 1 5"]);
    assert_eq!(board.chip().requests, 2);
}

#[test]
fn a_release_runs_nothing_for_another_key() {
    let (home, _) = signer();
    let key = |name: &str| home.join(format!("keys/{name}.key")).display().to_string();
    let board = Running::new(Chip::release());
    // With the same ID, with an ID that the device does not know, and the key for updates.
    for name in ["foreign", "other-id", "lamp"] {
        for args in [&["priority 1 5"][..], &["priority 1 5", "--json"]] {
            let output = board.run(&[args, &["--key", &key(name)]].concat());
            assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
            let said = text(&[output.stdout, output.stderr].concat());
            assert!(
                said.contains("does not take this key for its shell")
                    && said.contains(if name == "other-id" {
                        "the ID 3"
                    } else {
                        "the ID "
                    }),
                "{said}"
            );
        }
    }
    let output = board.run(&["priority 1 5", "--key", &key("nobody")]);
    assert_ends(&output, 1, "", "cannot read the private key");
    // Without a key of this name, the message says how to get one.
    let mut command = board.command(&["priority 1 5"]);
    command.env("AURIS_HOME", "/no-auris");
    let output = run(command);
    assert_ends(
        &output,
        1,
        "",
        "`auris ota key lamp-shell --id 2` makes one",
    );
    assert_eq!(board.chip().hardware.changes, 0);
    // The right one still works.
    let output = board.run(&["priority 1 5", "--key", &key("lamp-shell")]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(board.chip().hardware.changes, 1);
}

/// A program can have a name of 32 characters, and the key for its shell has a longer one.
#[test]
fn a_program_with_the_longest_name_has_a_key_too() {
    const NAME: &str = "greenhouse-light-and-heater-cont";
    assert_eq!(NAME.len(), 32);
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("shell-long-name");
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let start = |args: &[&str]| {
        let mut command = auris(&home);
        command.env("AURIS_HOME", &home).args(args);
        if args[0] == "shell" {
            // As in `command`.
            command.env("PATH", "");
        }
        run(command)
    };
    let key = format!("{NAME}-shell");
    let output = start(&["ota", "key", &key, "--id", "2"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let mut chip = Chip::release();
    chip.hardware.keys = vec![(2, fs::read(home.join(format!("{key}.pub"))).unwrap())];
    let shell = SignedShell::new(NAME, Groups::LOOK_AND_CONTROL, APPS);
    chip.signed = Some((shell, Reader::new()));
    let board = Running::new(chip);
    board.board.unlock();
    let output = start(&["shell", "--port", &board.board.name, "version"]);
    assert_ends(&output, 0, &format!("{NAME} 0.3.0, confirmed\n"), "");
}

#[test]
fn nobody_signs_in_without_random_numbers() {
    let mut chip = Chip::release();
    chip.hardware.random = None;
    let board = Running::new(chip);
    let output = board.run(&["priority 1 5"]);
    assert_ends(&output, 1, "", "the device has no random numbers");
    // The time needs a signature too, so it fails for the same reason.
    let output = time_set(&board, &[]);
    assert_ends(&output, 1, "", "the device has no random numbers");
    let chip = board.chip();
    assert_eq!((chip.hardware.changes, chip.hardware.checks), (0, 0));
}

/// The chip resets at each frame, before and after it has taken it.
#[test]
fn a_release_that_restarts_runs_nothing_twice() {
    let cases = [
        (0, false, 0, 1),
        (0, true, 0, 1),
        // Somebody signs in to the new one by themselves.
        (1, false, 0, 1),
        (1, true, 0, 1),
        (2, false, 3, 0),
        (2, true, 3, 1),
    ];
    all(cases.len(), |number| {
        let (at, after, code, changes) = cases[number];
        let mut chip = Chip::release();
        chip.resets_at = Some((at, after));
        let board = Running::new(chip);
        let output = board.run(&["priority 1 5"]);
        assert_eq!(output.status.code(), Some(code), "{number}: {output:?}");
        assert_eq!(board.chip().hardware.changes, changes, "{number}");
    });
}

/// One session goes on for the commands of half a minute. After that, or a restart, `auris` signs in anew.
#[test]
fn a_person_signs_in_once() {
    let board = Running::new(Chip::release());
    let mut terminal = board.open();
    terminal.press("upt\t\r");
    terminal.wait_for("1 min 1 s\n");
    terminal.press("priority 1 5\r");
    terminal.wait_for("has priority 5 until");
    // One to sign in, and one for each command.
    assert_eq!(board.chip().hardware.checks, 3);
    // The clock of the device can be faster, and then its minute is over first.
    board.chip().hardware.now += 61 * 1_000_000;
    terminal.press("priority 1 6\r");
    terminal.wait_for("has priority 6 until");
    assert_eq!(board.chip().hardware.checks, 5);
    board.chip().reset();
    terminal.press("priority 1 7\r");
    terminal.wait_for("has priority 7 until");
    assert_eq!(board.chip().hardware.checks, 7);
    sleep(Duration::from_secs(31));
    terminal.press("priority 1 8\r");
    terminal.wait_for("has priority 8 until");
    assert_eq!(board.chip().hardware.checks, 9);
    assert_eq!(board.chip().hardware.changes, 4);
    terminal.press("\x04");
    assert_eq!(terminal.end(), Some(0));
}
