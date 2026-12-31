//! Both ways into the shell, over a line that loses, damages, doubles and cuts what goes over it.

use std::{any::Any, cell::RefCell, fmt::Write};

use auris_crash::{Kind, Record, Text};
use auris_link::{Reader, Receiver, encode, room};
use auris_shell::{
    Activity, App, Arguments, BUFFER, Command, Commands, Device, LastUse, MAX_APP, MAX_COMMAND,
    MAX_FRAME, MAX_LINE, NotChanged, Refusal, Reply, Request, Shell, Sleep, State, Thread,
    kind_in_image,
};

/// What the commands of the program get. It notes which of them ran.
#[derive(Default)]
struct Program(RefCell<Vec<String>>);

const NONE: &Commands = &Commands::new(&[]);

struct Chip {
    version: Option<([u16; 3], State)>,
    /// How often the command `threads` ran.
    runs: usize,
    count: usize,
    uptime: u64,
    /// The latest first.
    crashes: Vec<Record>,
    sleep: Option<Sleep>,
    locks: Vec<(&'static str, u32, u32)>,
    /// What changed something, in this order.
    done: Vec<Done>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Done {
    Priority(u8, u8),
    /// The outputs are off.
    Stop,
    Restart,
}

impl Chip {
    fn acts(&self) -> usize {
        self.runs + self.done.len()
    }
}

impl Device for Chip {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        self.version
    }

    fn uptime(&mut self) -> u64 {
        self.uptime
    }

    fn crash(&mut self, before: u32) -> Option<Record> {
        let older = |record: &&Record| record.sequence < before;
        self.crashes.iter().find(older).copied()
    }

    fn set_priority(&mut self, thread: u8, level: u8) -> Result<&'static str, NotChanged> {
        match thread {
            0 | 1 => {
                self.done.push(Done::Priority(thread, level));
                Ok(["panel", "console"][usize::from(thread)])
            }
            2 => Err(NotChanged::System),
            _ => Err(NotChanged::NoThread),
        }
    }

    fn stop(&mut self) {
        self.done.push(Done::Stop);
    }

    fn power(&mut self, out: &mut dyn std::fmt::Write) -> std::fmt::Result {
        let Some(sleep) = self.sleep else {
            return NeverSleeps.power(out);
        };
        auris_shell::power(out, sleep, self.uptime, |each| {
            for (name, held, limit) in &self.locks {
                each(name, *held, *limit);
            }
        })
    }

    fn restart(&mut self) {
        self.done.push(Done::Restart);
    }

    fn threads(&mut self, each: &mut dyn FnMut(usize, Thread)) {
        self.runs += 1;
        let activities = [Activity::Waiting, Activity::Running, Activity::Ready];
        for number in 0..self.count {
            each(
                number,
                Thread {
                    name: ["panel", "console", "a thread with a long name"][number % 3],
                    priority: [7, 2, 31][number % 3],
                    activity: activities[number % 3],
                    stack_used: [1204, 940, 101_600][number % 3],
                    stack_size: [4096, 4096, 104_848][number % 3],
                    #[cfg(feature = "times")]
                    ran: [61_234_567, 999, 4_000_000][number % 3],
                },
            );
        }
    }
}

/// Says only what the trait itself says.
struct NeverSleeps;

impl Device for NeverSleeps {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        unreachable!()
    }
    fn uptime(&mut self) -> u64 {
        unreachable!()
    }
    fn threads(&mut self, _: &mut dyn FnMut(usize, Thread)) {
        unreachable!()
    }
    fn crash(&mut self, _: u32) -> Option<Record> {
        unreachable!()
    }
    fn set_priority(&mut self, _: u8, _: u8) -> Result<&'static str, NotChanged> {
        unreachable!()
    }
    fn stop(&mut self) {
        unreachable!()
    }
    fn restart(&mut self) {
        unreachable!()
    }
}

/// A device whose one reader has a shell behind it.
struct Running {
    reader: Reader<BUFFER>,
    shell: Shell,
    program: Program,
    chip: Chip,
}

impl Running {
    fn new() -> Self {
        Self::with(NONE)
    }

    fn with(commands: &'static Commands) -> Self {
        Self {
            reader: Reader::new(),
            shell: Shell::new("lamp", commands),
            program: Program::default(),
            chip: Chip {
                version: Some(([0, 3, 0], State::Confirmed)),
                runs: 0,
                count: 3,
                uptime: 0,
                crashes: Vec::new(),
                sleep: None,
                locks: Vec::new(),
                done: Vec::new(),
            },
        }
    }

    /// Returns what the device sends.
    fn send(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut sent = Vec::new();
        for &byte in bytes {
            if let Some(input) = self.reader.take(byte) {
                let mut send = |bytes: &[u8]| {
                    assert!((1..=MAX_FRAME).contains(&bytes.len()));
                    sent.extend(bytes);
                };
                let (cx, chip) = (&self.program, &mut self.chip);
                self.shell.take(&input, cx, chip, &mut send);
            }
        }
        sent
    }

    /// The driver lost input.
    fn take_cut(&mut self) {
        let cut = self.reader.lost().unwrap();
        let (cx, chip) = (&self.program, &mut self.chip);
        self.shell.take(&cut, cx, chip, &mut |_| ());
    }

    fn type_in(&mut self, keys: &str) -> String {
        String::from_utf8(self.send(keys.as_bytes())).unwrap()
    }

    fn ask(&mut self, number: u16, request: Request) -> Vec<Answer> {
        answers(&self.send(&frame(number, request)))
    }

    fn run(&mut self, number: u16, line: &str) -> Vec<Answer> {
        self.ask(number, Request::Run { session: 1, line })
    }

    fn opened() -> Self {
        let mut device = Self::new();
        device.ask(1, Request::Open { session: 1 });
        device
    }
}

fn frame(number: u16, request: Request) -> Vec<u8> {
    let mut buffer = [0; 200];
    encode(&mut buffer, request.kind(), number, |to| request.write(to))
        .unwrap()
        .to_vec()
}

#[derive(Debug, PartialEq, Eq, Clone)]
enum Answer {
    Opened(u32, State, u8, String),
    /// App, name, arguments and help.
    Command([String; 4]),
    Started,
    Output(u16, String),
    Ended(u16, Option<String>),
    Refused(Refusal),
}

/// Everything that is in frames.
fn answers(bytes: &[u8]) -> Vec<Answer> {
    let mut receiver = Receiver::<200>::new();
    let mut found = Vec::new();
    for &byte in bytes {
        let Some(frame) = receiver.take(byte) else {
            continue;
        };
        found.push(match Reply::read(&frame).expect("a reply") {
            Reply::Opened {
                session,
                state,
                commands,
                name,
                version,
            } => {
                assert!(version == [0, 3, 0] || state == State::Unknown);
                Answer::Opened(session, state, commands, name.into())
            }
            Reply::Command {
                app,
                name,
                arguments,
                help,
            } => Answer::Command([app, name, arguments, help].map(Into::into)),
            Reply::Started => Answer::Started,
            Reply::Output { at, text } => {
                Answer::Output(at, String::from_utf8(text.to_vec()).unwrap())
            }
            Reply::Ended { length, problem } => Answer::Ended(length, problem.map(Into::into)),
            Reply::Refused(why) => Answer::Refused(why),
            other => panic!("only a shell with signatures sends {other:?}"),
        });
    }
    found
}

/// The text of a command that worked, if nothing of it is missing.
fn output(answers: &[Answer]) -> String {
    let (end, parts) = answers.split_last().unwrap();
    let (start, parts) = parts.split_first().unwrap();
    assert_eq!(*start, Answer::Started);
    let mut all = String::new();
    for part in parts {
        let Answer::Output(at, text) = part else {
            panic!("{part:?}");
        };
        assert_eq!(usize::from(*at), all.len() % 65536);
        all += text;
    }
    assert_eq!(*end, Answer::Ended((all.len() % 65536) as u16, None));
    all
}

#[cfg(feature = "times")]
const THREADS: &str = " #  NAME              PRIORITY  STATE    PROCESSOR TIME  MOST STACK USED
 0  panel                    7  waiting        61.234 s      1,204 of 4,096
 1  console                  2  running         0.000 s      940 of 4,096
 2  a thread with a long name        31  ready           4.000 s      101,600 of 104,848
since the start: 0.000 s
";
#[cfg(not(feature = "times"))]
const THREADS: &str = " #  NAME              PRIORITY  STATE    MOST STACK USED
 0  panel                    7  waiting  1,204 of 4,096
 1  console                  2  running  940 of 4,096
 2  a thread with a long name        31  ready    101,600 of 104,848
";
const HELP: &str = "\
crashes                      Shows what the last crashes left behind
help [app]                   Lists the commands, all or those of one app
power                        Says how it sleeps, and what keeps it awake
priority <thread> <1 to 30>  Changes the priority of a thread, until the restart
restart                      Switches the outputs off, and restarts
threads                      Lists the threads, and how deep their stacks went
uptime                       Says how long the device has run
version                      Says which version runs, and if it is on trial
";
const COUNT: u8 = 8;

#[test]
fn a_program_on_the_computer_runs_commands() {
    let mut device = Running::new();
    assert_eq!(
        device.ask(1, Request::Open { session: 1 }),
        [Answer::Opened(1, State::Confirmed, COUNT, "lamp".into())]
    );
    let mut names = Vec::new();
    for command in 0..COUNT {
        match &device.ask(2, Request::List { command })[..] {
            [Answer::Command([app, name, arguments, help])] => {
                assert_eq!(app, "");
                let call = format!("{name} {arguments}");
                names.push(format!("{call:<27}  {help}\n"));
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(names.concat(), HELP);
    let none = [Answer::Refused(Refusal::Unknown)];
    assert_eq!(device.ask(2, Request::List { command: COUNT }), none);

    assert_eq!(output(&device.run(3, "help")), HELP);
    assert_eq!(output(&device.run(4, "threads")), THREADS);
    assert_eq!(
        output(&device.run(5, "  version ")),
        "lamp 0.3.0, confirmed\n"
    );
    device.chip.version = Some(([0, 3, 0], State::OnTrial));
    assert_eq!(output(&device.run(6, "version")), "lamp 0.3.0, on trial\n");
    device.chip.version = None;
    let problem = "flash does not say which version this is";
    let failed = [Answer::Started, Answer::Ended(0, Some(problem.into()))];
    assert_eq!(device.run(7, "version"), failed);
    // Its end can be asked for again too.
    device.chip.version = Some(([0, 3, 0], State::Confirmed));
    assert_eq!(device.run(7, "version"), failed[1..]);
}

#[test]
fn uptime_leaves_out_what_is_zero_in_front() {
    let day = 24 * 3600;
    for (seconds, text) in [
        (0, "0 s\n"),
        (59, "59 s\n"),
        (60, "1 min 0 s\n"),
        (3 * 3600 + 5, "3 h 0 min 5 s\n"),
        (
            200 * day + 23 * 3600 + 59 * 60 + 59,
            "200 d 23 h 59 min 59 s\n",
        ),
    ] {
        let mut device = Running::opened();
        device.chip.uptime = seconds * 1_000_000 + 999_999;
        assert_eq!(output(&device.run(2, "uptime")), text);
    }
}

#[test]
fn power_says_how_it_sleeps_and_what_keeps_it_awake() {
    let mut device = Running::opened();
    device.chip.uptime = 125_000_000;
    let none = "sleep      never. auris.toml has no [services.sleep]\n";
    assert_eq!(output(&device.run(1, "power")), none);

    let light = |broken| Sleep::Light {
        times: 1204,
        by_pins: 3,
        slept: 61_000_000,
        latest: 1_045,
        margin: 1_450,
        broken,
    };
    device.chip.sleep = Some(light(false));
    assert_eq!(
        output(&device.run(2, "power")),
        "sleep      light, while all threads wait
slept      1 min 1 s of 2 min 5 s, 1204 times
woken by   a pin 3 times, otherwise the time
deadlines  at most 1.045 ms late. It wakes 1.450 ms before them
awake for  nothing
"
    );
    device.chip.locks = vec![
        ("calibration", 14_900, 120_000),
        ("a\x1b[2Jb", 2_100, 1_500),
        ("radio", 0, 0),
    ];
    device.chip.sleep = Some(light(true));
    assert_eq!(
        output(&device.run(3, "power")),
        "sleep      light, but the chip did not fall asleep, so it stays awake
awake for  calibration, 14 s of 120 s
awake for  a [2Jb, 2 s of 2 s, TOO LONG
awake for  radio
"
    );

    device.chip.locks.clear();
    for (every, woken, text) in [
        (
            900_000_000,
            Some((true, 0)),
            ", and wakes every 15 min 0 s\nwoken by   the time\n",
        ),
        (
            0,
            Some((true, 1 << 4 | 1 << 39)),
            "\nwoken by   GPIO 4 39\n",
        ),
        (0, None, "\nwoken by   nothing, this start is no wake-up\n"),
    ] {
        device.chip.sleep = Some(Sleep::Deep { every, woken });
        let expected =
            format!("sleep      deep, when the program asks for it{text}awake for  nothing\n");
        assert_eq!(output(&device.run(4, "power")), expected);
        device = {
            let mut next = Running::opened();
            next.chip.uptime = 0;
            next
        };
    }
}

#[test]
fn crashes_come_with_the_latest_first_and_steer_no_terminal() {
    let mut device = Running::opened();
    assert_eq!(output(&device.run(1, "crashes")), "no crash records\n");
    let record = |kind, sequence, uptime_us, message| Record {
        sequence,
        ..Record::new(kind, uptime_us, Text::new("panel"), message)
    };
    let mut fault = record(Kind::Panic, 9, 1_002_003, "a\x1b[2Jb\r\nc");
    fault.address = Some(0x400d_1234);
    device.chip.crashes = vec![
        fault,
        record(Kind::Watchdog, 8, 61_000_000, "no sign of life"),
        record(Kind::Deadline, 7, 0, "no check-in for 500 ms"),
    ];
    assert_eq!(
        output(&device.run(2, "crashes")),
        "9. panic in \"panel\", 1.002 s after the start
   a [2Jb  c
   at 0x400d1234
8. hang in \"panel\", later than 61.000 s after the start
   no sign of life
7. missed deadline in \"panel\", at an unknown time
   no check-in for 500 ms
"
    );
}

#[test]
fn restart_happens_once() {
    let mut device = Running::opened();
    let answer = device.run(2, "restart");
    assert_eq!(device.chip.done, [Done::Stop, Done::Restart]);
    let text = "the outputs are off, and the device restarts\n";
    assert_eq!(output(&answer), text);
    // The same number does not restart it again. After a real restart, the session is gone.
    device.run(2, "restart");
    assert_eq!(device.chip.done.len(), 2);
    let mut device = Running::new();
    let refused = [Answer::Refused(Refusal::NoSession)];
    assert_eq!(device.run(2, "restart"), refused);
    assert_eq!(device.chip.done, []);

    // At the prompt, no new prompt comes any more.
    device.type_in("\r");
    let text = device.type_in("restart\r");
    assert!(text.ends_with("the device restarts\r\n"), "{text:?}");
    assert_eq!(device.chip.done, [Done::Stop, Done::Restart]);
}

/// All of the output is out before the restart, and none before the outputs are off.
#[test]
fn the_reply_goes_out_between_the_stop_and_the_restart() {
    use std::{cell::RefCell, rc::Rc};
    struct Noting(Chip, Rc<RefCell<Vec<&'static str>>>);
    impl Device for Noting {
        fn version(&mut self) -> Option<([u16; 3], State)> {
            self.0.version()
        }
        fn uptime(&mut self) -> u64 {
            self.0.uptime()
        }
        fn threads(&mut self, each: &mut dyn FnMut(usize, Thread)) {
            self.0.threads(each);
        }
        fn crash(&mut self, before: u32) -> Option<Record> {
            self.0.crash(before)
        }
        fn set_priority(&mut self, thread: u8, level: u8) -> Result<&'static str, NotChanged> {
            self.0.set_priority(thread, level)
        }
        fn stop(&mut self) {
            self.1.borrow_mut().push("off");
        }
        fn restart(&mut self) {
            self.1.borrow_mut().push("restart");
        }
    }
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut chip = Noting(Running::new().chip, log.clone());
    let (mut shell, mut reader) = (Shell::new("lamp", NONE), Reader::<BUFFER>::new());
    let line = "restart";
    let bytes = [
        frame(1, Request::Open { session: 1 }),
        frame(2, Request::Run { session: 1, line }),
    ];
    for byte in bytes.concat() {
        if let Some(input) = reader.take(byte) {
            shell.take(&input, &Program::default(), &mut chip, &mut |_| {
                log.borrow_mut().push("sent")
            });
        }
    }
    // The answer to Open, and that the command has started. Then the output, and the end.
    assert_eq!(
        *log.borrow(),
        ["sent", "sent", "off", "sent", "sent", "restart"]
    );
}

#[test]
fn restart_is_refused_unless_the_version_is_confirmed() {
    for version in [
        Some(([0, 3, 0], State::OnTrial)),
        Some(([0, 3, 0], State::Unknown)),
        None,
    ] {
        let mut device = Running::opened();
        device.chip.version = version;
        let answer = device.run(2, "restart");
        assert!(
            matches!(&answer[..], [Answer::Started, Answer::Ended(0, Some(why))] if why.contains("trial")),
            "{answer:?}"
        );
        let text = device.type_in("\rrestart\r");
        assert!(text.contains("trial") && text.ends_with("lamp> "), "{text}");
        assert_eq!(device.chip.done, []);
    }
}

#[test]
fn priority_changes_only_threads_of_the_program() {
    let mut device = Running::opened();
    let text = "console has priority 30 until the next restart\n";
    assert_eq!(output(&device.run(2, "priority 1 30")), text);
    output(&device.run(3, "priority  0  1 "));
    let done = [Done::Priority(1, 30), Done::Priority(0, 1)];
    assert_eq!(device.chip.done, done);
    for (line, word) in [("priority 2 5", "system"), ("priority 255 5", "no thread")] {
        let answer = device.run(device.chip.done.len() as u16 + 10, line);
        assert!(
            matches!(&answer[..], [Answer::Started, Answer::Ended(0, Some(why))] if why.contains(word)),
            "{answer:?}"
        );
        device = Running::opened();
        device.chip.done = done.to_vec();
    }
    for line in [
        "priority",
        "priority 1",
        "priority 1 0",
        "priority 1 31",
        "priority 1 2 3",
        "priority 256 2",
        "priority 1 258",
        "priority 1 99999999999999999999",
        "priority +1 2",
        "priority -1 2",
        "priority 1 2x",
        "priority 0x1 2",
        "priority console 2",
        "priority 1,2",
    ] {
        let refused = [Answer::Refused(Refusal::Arguments)];
        assert_eq!(device.run(9, line), refused, "{line}");
        let text = device.type_in(&format!("\r{line}\r"));
        assert!(text.contains("does not take these arguments"), "{text}");
    }
    assert_eq!(device.chip.done, done);
}

/// The place in the output counts on from 0 after 65,535.
#[test]
fn a_long_output_comes_whole() {
    let mut device = Running::opened();
    device.chip.count = 3000;
    let text = output(&device.run(1, "threads"));
    assert!(text.len() > 2 * 65536);
    // With processor times, the last line says since when they count.
    let lines = if cfg!(feature = "times") { 3002 } else { 3001 };
    assert_eq!(text.lines().count(), lines);
}

/// The processor times are shown beside the time that they are a part of.
#[cfg(feature = "times")]
#[test]
fn threads_says_since_when_the_time_counts() {
    let mut device = Running::opened();
    device.chip.uptime = 93_784_005_000;
    let text = output(&device.run(1, "threads"));
    assert!(text.ends_with("\nsince the start: 93784.005 s\n"), "{text}");
}

#[test]
fn a_line_that_is_not_exact_does_not_run() {
    let mut device = Running::opened();
    for (line, why) in [
        ("thread", Refusal::Unknown),
        ("threadss", Refusal::Unknown),
        ("Threads", Refusal::Unknown),
        ("threads 1", Refusal::Arguments),
        ("threads threads", Refusal::Arguments),
        ("\"threads\"", Refusal::Unknown),
        (" ", Refusal::Unknown),
    ] {
        assert_eq!(device.run(2, line), [Answer::Refused(why)], "{line:?}");
    }
    // These are no requests at all.
    let long = "x".repeat(MAX_LINE + 1);
    for line in [
        "",
        "threads\n",
        "threads\r",
        "thr\0eads",
        "threads\u{e9}",
        &long,
    ] {
        assert_eq!(device.run(2, line), [], "{line:?}");
    }
    assert_eq!(
        device.run(2, &long[1..]),
        [Answer::Refused(Refusal::Unknown)]
    );
    assert_eq!(device.chip.runs, 0);
    // A refused number was not used up.
    output(&device.run(2, "threads"));
}

#[test]
fn a_command_runs_once() {
    let mut device = Running::new();
    let unknown = [Answer::Refused(Refusal::NoSession)];
    assert_eq!(device.run(5, "threads"), unknown);
    device.ask(4, Request::Open { session: 1 });
    let end = device.run(5, "threads").pop().unwrap();
    // The end got lost. Opening the same session again forgets nothing.
    for _ in 0..3 {
        assert_eq!(device.run(5, "threads"), std::slice::from_ref(&end));
        device.ask(4, Request::Open { session: 1 });
    }
    assert_eq!(device.chip.runs, 1);
    output(&device.run(6, "threads"));
    // Late ones, up to half of all numbers.
    for number in [5, 1, 0, 65535, 6u16.wrapping_sub(0x8000)] {
        let late = [Answer::Refused(Refusal::TooLate)];
        assert_eq!(device.run(number, "threads"), late, "{number}");
    }
    assert_eq!(device.chip.runs, 2);
    // The numbers start again after 65,535.
    for number in [30_000, 60_000, 65_535, 0, 1] {
        output(&device.run(number, "threads"));
    }
    assert_eq!(device.chip.runs, 7);

    // Another session, as after a restart of the program on the computer.
    device.ask(1, Request::Open { session: 2 });
    assert_eq!(device.run(2, "threads"), unknown);
    let line = "threads";
    output(&device.ask(2, Request::Run { session: 2, line }));
    assert_eq!(device.chip.runs, 8);
}

/// The message in a frame, spoiled at every place, with text around it. It runs once at most, the same
/// request again brings its end, and a second of silence brings the prompt back.
#[test]
fn a_spoiled_frame_never_runs_twice_and_does_not_swallow_the_prompt() {
    for line in ["threads", "priority 1 30"] {
        spoil(line);
    }
}

fn spoil(line: &str) {
    let good = frame(9, Request::Run { session: 1, line });
    let mut spoiled = Vec::new();
    for at in 0..good.len() {
        for bit in 0..8 {
            let mut bytes = good.clone();
            bytes[at] ^= 1 << bit;
            spoiled.push(bytes);
        }
        let mut missing = good.clone();
        missing.remove(at);
        let mut double = good.clone();
        double.insert(at, good[at]);
        spoiled.extend([missing, double]);
        spoiled.extend([good[..at].to_vec(), good[at + 1..].to_vec()]);
        spoiled.extend([
            [&good[..], &good[..at]].concat(),
            [&good[..at], &good].concat(),
        ]);
    }
    spoiled.push([&good[..], &good, &good].concat());
    // Where all of it is gone, nothing was spoiled.
    spoiled.retain(|bytes| !bytes.is_empty());
    for (n, bytes) in spoiled.iter().enumerate() {
        // In front: nothing, text without Enter, an open prompt, and one with half a line.
        for before in ["", "thre", "\r", "\rthre"] {
            let mut device = Running::opened();
            device.type_in(before);
            device.send(bytes);
            assert!(device.chip.acts() <= 1, "{n}");
            let end = device.run(9, line).pop().unwrap();
            assert!(matches!(end, Answer::Ended(_, None)), "{n}: {end:?}");
            assert_eq!(device.chip.acts(), 1, "{n}");

            let mut device = Running::opened();
            device.type_in(before);
            device.send(bytes);
            let runs = device.chip.acts();
            assert!(runs <= 1, "{n}");
            device.reader.quiet();
            // The line that was there may be lost, but then it says so. The next one works.
            device.type_in("ads\r");
            assert_eq!(device.chip.acts(), runs, "{n} made a line of two halves");
            let text = device.type_in("\rthreads\r");
            assert!(text.contains("1,204 of 4,096"), "{n}: {text}");
            assert_eq!(device.chip.acts(), runs + 1, "{n}");
        }
    }
}

#[test]
fn a_person_types_in_any_terminal() {
    let mut device = Running::new();
    // Nothing shows, and nothing runs, before the first Enter.
    assert_eq!(device.type_in("threads\x03\x0c\x08x"), "");
    assert_eq!(device.type_in("\r"), "\r\nlamp> ");
    let on_screen = |text: &str| text.replace('\n', "\r\n");
    assert_eq!(
        device.type_in("threads\r"),
        format!("threads\r\n{}lamp> ", on_screen(THREADS))
    );
    // Terminals send Enter in three ways.
    for enter in ["\r", "\n", "\r\n"] {
        let version = "version\r\nlamp 0.3.0, confirmed\r\nlamp> ";
        assert_eq!(device.type_in(&format!("version{enter}")), version);
    }
    assert_eq!(device.type_in("\r\n\r\n\n"), "\r\nlamp> ".repeat(3));
    // Backspace of both kinds, and not further than the start.
    assert_eq!(device.type_in("\x08\x7f"), "");
    assert_eq!(device.type_in("hx\x08elpp\x7f"), "hx\x08 \x08elpp\x08 \x08");
    assert_eq!(device.type_in("\x0c"), "\r\nlamp> help");
    let help = format!("\r\n{}lamp> ", on_screen(HELP));
    assert_eq!(device.type_in("\r"), help);
    assert_eq!(device.type_in("threads\x03"), "threads^C\r\nlamp> ");
    assert_eq!(device.chip.runs, 1);
    let unknown = "x\r\nthere is no such command. Type help to see them\r\nlamp> ";
    assert_eq!(device.type_in("x\r"), unknown);
    let arguments =
        "help me\r\nthis command does not take these arguments. Type help to see them\r\nlamp> ";
    assert_eq!(device.type_in("help me\r"), arguments);
    device.chip.version = None;
    let text = device.type_in("version\r");
    assert!(text.contains("\r\nflash does not say which version this is\r\nlamp> "));
}

#[test]
fn a_line_that_is_not_whole_does_not_run() {
    let mut device = Running::new();
    device.type_in("\r");
    // An arrow key, and a letter that is not ASCII. The rest of the line does not count either.
    for keys in ["\x1b[Athreads\r", "\u{e9}\x08\x08threads\r", "thr\teads\r"] {
        let text = device.type_in(keys);
        assert!(text.contains("a character that no command knows"), "{text}");
    }
    let long = format!("threads{}\r", " ".repeat(MAX_LINE - 7));
    device.type_in(&long);
    assert_eq!(device.chip.runs, 1, "a line of 120 characters runs");
    let text = device.type_in(&format!(" {long}"));
    assert!(text.contains("more than 120 characters"), "{text}");

    // The driver lost something in the middle.
    device.type_in("rm thr");
    device.take_cut();
    assert_eq!(device.type_in("eads\r"), "");
    device.reader.quiet();
    let text = device.type_in("threads\r");
    assert!(text.contains("some of this line got lost"), "{text}");
    assert_eq!(device.chip.runs, 1);
    device.type_in("threads\r");
    assert_eq!(device.chip.runs, 2);
}

/// What is left of a line can be a command too, and must not pass for the whole one.
#[test]
fn a_line_that_lost_its_start_does_not_run() {
    let zero = |device: &mut Running| _ = device.send(b"\0heater");
    let lost = |device: &mut Running| {
        device.take_cut();
        device.type_in("x");
    };
    for lose in [&zero as &dyn Fn(&mut Running), &lost] {
        let mut device = Running::new();
        device.type_in("\r");
        lose(&mut device);
        device.reader.quiet();
        let text = device.type_in(" restart\r");
        assert!(text.contains("some of this line got lost"), "{text}");
        assert_eq!(device.chip.done, []);
        // The next one is whole.
        device.type_in("restart\r");
        assert_eq!(device.chip.done, [Done::Stop, Done::Restart]);
    }
}

/// A program on the computer takes over, so half a line of a person must not stay.
#[test]
fn a_frame_closes_the_prompt() {
    let mut device = Running::opened();
    for bytes in [
        frame(1, Request::List { command: 0 }),
        // One of an update, which the shell does not answer.
        {
            let mut buffer = [0; room(0)];
            encode(&mut buffer, 1, 1, |_| ()).unwrap().to_vec()
        },
    ] {
        device.type_in("\rthre");
        device.send(&bytes);
        assert_eq!(device.type_in("ads\r"), "\r\nlamp> ");
        assert_eq!(device.chip.runs, 0);
    }
}

/// Five million bytes. Nothing in them is a command, and the shell still works.
#[test]
fn noise_runs_nothing() {
    let mut device = Running::opened();
    let mut x = 1u32;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        // Many zeros and Enter keys, so that many short frames and lines end.
        match x >> 24 {
            0..20 => 0,
            20..40 => b'\r',
            _ => (x >> 8) as u8,
        }
    })
    .take(5_000_000)
    .collect();
    for part in noise.chunks(999) {
        assert_eq!(answers(&device.send(part)), []);
        device.reader.quiet();
    }
    assert_eq!(device.chip.runs, 0);
    assert_eq!(device.chip.done, []);
    device.type_in("\r\r");
    device.type_in("threads\r");
    device.ask(7, Request::Open { session: 1 });
    output(&device.run(8, "threads"));
    assert_eq!(device.chip.runs, 2);
}

#[test]
fn messages_come_back_and_only_whole_ones() {
    let same = |bytes: &[u8], request: Request| {
        let mut receiver = Receiver::<200>::new();
        let frame = bytes.iter().find_map(|&b| {
            let frame = receiver.take(b)?;
            Some((frame.kind, frame.message.to_vec()))
        });
        let (kind, message) = frame.unwrap();
        let frame = |message| auris_link::Frame {
            kind,
            number: 0,
            message,
        };
        assert_eq!(Request::read(&frame(&message)), Some(request));
        assert_eq!(Reply::read(&frame(&message)), None);
        message
    };
    // As the tables in the source and in the proposal say it.
    let session = 0x0403_0201;
    let request = Request::Open { session };
    assert_eq!(same(&frame(1, request), request), [1, 2, 3, 4]);
    let request = Request::List { command: 9 };
    assert_eq!(same(&frame(1, request), request), [9]);
    let line = "help";
    let request = Request::Run { session, line };
    assert_eq!(same(&frame(1, request), request), *b"\x01\x02\x03\x04help");

    // Every kind with every length. Text is `a`, and all other numbers are 1.
    let mut device = Running::opened();
    for kind in 0..=255 {
        for length in 0..130 {
            let message = |at: usize| if at < 12 { 1 } else { b'a' };
            let message: Vec<u8> = (0..length).map(message).collect();
            let mut buffer = [0; 200];
            let bytes = encode(&mut buffer, kind, 1, |to| to.put(&message)).unwrap();
            let is_request = match kind {
                16 => length == 4,
                17 => length == 1,
                // The first of its text are no visible characters here.
                _ => false,
            };
            let sent = device.send(bytes);
            assert_eq!(!sent.is_empty(), is_request, "{kind}, {length} bytes");
            let frame = auris_link::Frame {
                kind,
                number: 0,
                message: &message,
            };
            let is_reply = match kind {
                144 => length == 12 || (13..=12 + 32).contains(&length),
                146 => (3..=115).contains(&length),
                147 => length == 3,
                148 => length == 1,
                149 => length == 1,
                150 => length == 0,
                151 => (50..=81).contains(&length),
                _ => false,
            };
            assert_eq!(Reply::read(&frame).is_some(), is_reply, "{kind}, {length}");
        }
    }
}

#[test]
fn the_longest_frame_fits_into_the_send_buffer() {
    let mut buffer = [0; 200];
    let text = [0; auris_shell::MAX_OUTPUT];
    let reply = Reply::Output { at: 0, text: &text };
    let bytes = encode(&mut buffer, reply.kind(), 1, |to| reply.write(to)).unwrap();
    assert_eq!(bytes.len(), MAX_FRAME);
}

#[test]
#[should_panic(expected = "1 to 32 visible ASCII characters")]
fn a_name_that_does_not_fit_is_refused() {
    Shell::new("a name that has more than 32 characters", NONE);
}

#[test]
fn a_mark_is_found() {
    use auris_shell::Kind;
    let kind = |parts: &[&[u8]]| kind_in_image(&parts.concat());
    let mark = |kind: u8| [&b"\x01AurisShell\x01"[..], &[kind]].concat();
    let [open, signed, without_key] = [1, 2, 3].map(mark);
    assert_eq!(kind(&[b"code", &open, b"more"]), Some(Kind::Open));
    assert_eq!(kind(&[b"code", &signed]), Some(Kind::Signed));
    assert_eq!(kind(&[&without_key]), Some(Kind::WithoutKey));
    // A kind that does not exist yet, and a mark at the very end.
    for unknown in [0, 4, 255] {
        assert_eq!(kind(&[&mark(unknown), b"more"]), Some(Kind::Open));
    }
    assert_eq!(kind(&[b"code", &open[..12]]), Some(Kind::Open));
    assert_eq!(kind(&[b"code", &open[..11], b"more"]), None);
    assert_eq!(kind(&[]), None);
    // The most open one counts, in any order.
    for (one, other, expected) in [
        (&open, &signed, Kind::Open),
        (&open, &without_key, Kind::Open),
        (&signed, &without_key, Kind::WithoutKey),
        (&signed, &signed, Kind::Signed),
    ] {
        assert_eq!(kind(&[one, b"code", other]), Some(expected));
        assert_eq!(kind(&[other, b"code", one]), Some(expected));
    }
}

/// Notes that it ran, with its arguments, and says so.
fn note(cx: &dyn Any, call: String, arguments: Arguments) -> Option<auris_shell::Result> {
    let out = arguments.end()?;
    let worked = writeln!(out, "{call}");
    let program = cx.downcast_ref::<Program>().unwrap();
    program.0.borrow_mut().push(call);
    Some(worked.map_err(Into::into))
}

const fn command(
    name: &'static str,
    arguments: &'static str,
    run: fn(&dyn Any, Arguments) -> Option<auris_shell::Result>,
) -> Command {
    Command::new(name, arguments, "Helps", run)
}

/// Each type that a command can take, with a number of its own in the name.
const TYPES: App = App::whole_program(&[
    command("u8", "<n>", |cx, mut a| {
        note(cx, format!("{:?}", a.take::<u8>()?), a)
    }),
    command("u64", "<n>", |cx, mut a| {
        note(cx, format!("{:?}", a.take::<u64>()?), a)
    }),
    command("i8", "<n>", |cx, mut a| {
        note(cx, format!("{:?}", a.take::<i8>()?), a)
    }),
    command("i64", "<n>", |cx, mut a| {
        note(cx, format!("{:?}", a.take::<i64>()?), a)
    }),
    command("bool", "<b>", |cx, mut a| {
        note(cx, format!("{:?}", a.take::<bool>()?), a)
    }),
    command("text", "<t>", |cx, mut a| {
        note(cx, format!("{:?}", a.take::<&str>()?), a)
    }),
    command("three", "<n> <t> <b>", |cx, mut a| {
        let all = (a.take::<u16>()?, a.take::<&str>()?, a.take::<bool>()?);
        note(cx, format!("{all:?}"), a)
    }),
]);

#[test]
fn arguments_have_to_be_exact() {
    let good = [
        ("u8 0", "0"),
        ("u8 255", "255"),
        ("u8   007 ", "7"),
        ("u64 18446744073709551615", "18446744073709551615"),
        ("i8 -128", "-128"),
        ("i8 127", "127"),
        ("i64 -9223372036854775808", "-9223372036854775808"),
        ("bool true", "true"),
        ("bool false", "false"),
        ("text a", "\"a\""),
        ("text \"two  words\"", "\"two  words\""),
        ("text \"\"", "\"\""),
        ("text it's", "\"it's\""),
        ("three 65535 \"a b\" true", "(65535, \"a b\", true)"),
    ];
    let bad = [
        "u8",
        "u8 256",
        "u8 -1",
        "u8 -0",
        "u8 +1",
        "u8 0x1",
        "u8 1.0",
        "u8 1 2",
        "u8 \"1\"",
        "u8 -",
        "u64 18446744073709551616",
        "u64 99999999999999999999999999",
        "i8 128",
        "i8 -129",
        "i8 -",
        "i8 --1",
        "i64 9223372036854775808",
        "i64 -9223372036854775809",
        "bool 1",
        "bool True",
        "bool \"true\"",
        "text",
        "text two words",
        "text \"no end",
        "text \"",
        "text \"a\"b",
        "text a\"b\"",
        "text a\"",
        "text \"a\"\"b\"",
        "three 1 a",
        "three 1 true",
        "three a 1 true",
        "three 1 a true b",
        "three 1 \"a true",
    ];
    const ALL: &Commands = &Commands::new(&[&TYPES]);
    let mut device = Running::with(ALL);
    device.ask(1, Request::Open { session: 1 });
    for (number, (line, value)) in (2..).zip(good) {
        assert_eq!(output(&device.run(number, line)), format!("{value}\n"));
    }
    let ran = device.program.0.borrow().len();
    assert_eq!(ran, good.len());
    for line in bad {
        // Nothing says that it has started, and the number is not used up.
        let refused = [Answer::Refused(Refusal::Arguments)];
        assert_eq!(device.run(100, line), refused, "{line}");
        let text = device.type_in(&format!("\r{line}\r"));
        assert!(text.contains("does not take these arguments"), "{text}");
        // The last frame closed it.
        assert!(text.ends_with("lamp> "), "{text}");
    }
    assert_eq!(device.program.0.borrow().len(), ran);
}

const LIGHTS: App = App::new(
    "lights",
    &[
        command("level", "<percent>", |cx, mut a| {
            note(cx, format!("lights at {}", a.take::<u8>()?), a)
        }),
        command("restart", "", |cx, a| note(cx, "lights again".into(), a)),
    ],
);
const HEATER: App = App::new(
    "heater",
    &[
        command("level", "<degrees>", |cx, mut a| {
            note(cx, format!("heater at {}", a.take::<u8>()?), a)
        }),
        command("off", "", |_, a| {
            a.end()?;
            Some(Err("it is off \u{e9}\x1b already".into()))
        }),
    ],
);
const APPS: &Commands = &Commands::new(&[&LIGHTS, &HEATER]);

#[test]
fn each_app_has_its_own_commands() {
    let mut device = Running::with(APPS);
    assert_eq!(
        device.ask(1, Request::Open { session: 1 }),
        [Answer::Opened(
            1,
            State::Confirmed,
            COUNT + 4,
            "lamp".into()
        )]
    );
    let mut listed = Vec::new();
    for command in COUNT..COUNT + 4 {
        match &device.ask(2, Request::List { command })[..] {
            [Answer::Command([app, name, arguments, _])] => {
                listed.push(format!("{app} {name} {arguments}"));
            }
            other => panic!("{other:?}"),
        }
    }
    let expected = [
        "lights level <percent>",
        "lights restart ",
        "heater level <degrees>",
        "heater off ",
    ];
    assert_eq!(listed, expected);
    let none = [Answer::Refused(Refusal::Unknown)];
    let command = COUNT + 4;
    assert_eq!(device.ask(2, Request::List { command }), none);
    assert_eq!(device.ask(2, Request::List { command: 255 }), none);

    assert_eq!(output(&device.run(3, "lights level 40")), "lights at 40\n");
    assert_eq!(output(&device.run(4, "heater  level 60")), "heater at 60\n");
    // Not the one that restarts the device.
    assert_eq!(output(&device.run(5, "lights restart")), "lights again\n");
    assert_eq!(device.chip.done, []);
    // The same number runs nothing again, also for a command of the program.
    device.run(5, "lights restart");
    assert_eq!(device.program.0.borrow().len(), 3);
    for (line, why) in [
        ("level 40", Refusal::Unknown),
        ("lights", Refusal::Unknown),
        ("lights off", Refusal::Unknown),
        ("lights threads", Refusal::Unknown),
        ("Lights level 40", Refusal::Unknown),
        ("lights level", Refusal::Arguments),
        ("lights level 40 1", Refusal::Arguments),
        ("lights lights level 40", Refusal::Unknown),
        ("help level", Refusal::Arguments),
        ("help lights level", Refusal::Arguments),
    ] {
        assert_eq!(device.run(9, line), [Answer::Refused(why)], "{line}");
    }
    assert_eq!(device.program.0.borrow().len(), 3);

    let apps = "\
lights level <percent>       Helps
lights restart               Helps
heater level <degrees>       Helps
heater off                   Helps
";
    assert_eq!(output(&device.run(10, "help")), format!("{HELP}{apps}"));
    let heater = "\
level <degrees>              Helps
off                          Helps
";
    assert_eq!(output(&device.run(11, "help heater")), heater);

    let text = device.type_in("\rheater level 7\r");
    assert!(text.ends_with("level 7\r\nheater at 7\r\nlamp> "), "{text}");
}

/// The computer takes only visible characters there. With others, it would never hear of the end.
#[test]
fn a_problem_of_the_program_arrives_whatever_is_in_it() {
    let mut device = Running::with(APPS);
    device.ask(1, Request::Open { session: 1 });
    let end = Answer::Ended(0, Some("it is off ??? already".into()));
    assert_eq!(device.run(2, "heater off"), [Answer::Started, end]);

    const LONG: &str = match str::from_utf8(&[b'x'; 500]) {
        Ok(text) => text,
        Err(_) => "",
    };
    let long = |_: &dyn Any, a: Arguments| a.end().map(|_| Err(LONG.into()));
    let commands = Box::leak(Box::new([Command::new("long", "", "", long)]));
    let app = Box::leak(Box::new(App::whole_program(commands)));
    let mut device = Running::with(Box::leak(Box::new(Commands::new(Box::leak(Box::new([
        &*app,
    ]))))));
    device.ask(1, Request::Open { session: 1 });
    let end = Answer::Ended(0, Some("x".repeat(112)));
    assert_eq!(device.run(2, "long"), [Answer::Started, end]);
}

#[test]
fn a_program_that_is_one_app_has_its_commands_beside_the_built_in_ones() {
    const ONE: App = App::whole_program(&[command("level", "<percent>", |cx, mut a| {
        note(cx, format!("at {}", a.take::<u8>()?), a)
    })]);
    const ALL: &Commands = &Commands::new(&[&ONE]);
    let mut device = Running::with(ALL);
    device.ask(1, Request::Open { session: 1 });
    assert_eq!(output(&device.run(2, "level 40")), "at 40\n");
    assert!(output(&device.run(3, "help")).ends_with("\nlevel <percent>              Helps\n"));
    let refused = [Answer::Refused(Refusal::Unknown)];
    for line in ["\"\" level 40", "\"\""] {
        assert_eq!(device.run(4, line), refused, "{line}");
    }
    let command = COUNT;
    let [Answer::Command([app, name, ..])] = &device.ask(5, Request::List { command })[..] else {
        panic!("no command");
    };
    assert_eq!((app.as_str(), name.as_str()), ("", "level"));
}

/// The longest description of a command, and as many commands as there can be. One place is left for `time`, which only
/// a release can have.
#[test]
fn the_longest_list_arrives() {
    let text = |length: usize| &*Box::leak("x".repeat(length).into_boxed_str());
    let run = |_: &dyn Any, a: Arguments| a.end().map(|_| Ok(()));
    let commands: Vec<_> = (0..254 - usize::from(COUNT))
        .map(|number| {
            let name = &*Box::leak(format!("command-{number:03}").into_boxed_str());
            Command::new(name, text(40), text(MAX_COMMAND - 40 - name.len()), run)
        })
        .collect();
    let app = Box::leak(Box::new(App::new(text(MAX_APP), commands.leak())));
    let apps = Box::leak(Box::new([&*app]));
    let mut device = Running::with(Box::leak(Box::new(Commands::new(apps))));
    let opened = device.ask(1, Request::Open { session: 1 });
    assert!(matches!(opened[..], [Answer::Opened(_, _, 254, _)]));
    for command in COUNT..254 {
        let answer = device.ask(2, Request::List { command });
        let [Answer::Command([app, name, _, _])] = &answer[..] else {
            panic!("{answer:?}");
        };
        assert_eq!(app, text(MAX_APP));
        assert_eq!(*name, format!("command-{:03}", command - COUNT));
    }
}

#[test]
fn a_line_of_an_app_starts_with_its_name() {
    for (text, expected) in [
        ("it is dark", "lights: it is dark"),
        ("one\ntwo", "lights: one\nlights: two"),
        ("", "lights: "),
    ] {
        let named = auris_shell::Named("lights", format_args!("{text}")).to_string();
        assert_eq!(named, expected);
        let half = text.len() / 2;
        let (a, b) = text.split_at(half);
        let named = auris_shell::Named("lights", format_args!("{a}{b}")).to_string();
        assert_eq!(named, expected);
    }
}

#[test]
fn power_says_when_the_device_sleeps_by_itself() {
    let mut text = String::new();
    auris_shell::unused(&mut text, None, true, 0, LastUse::Other("the cable")).unwrap();
    auris_shell::unused(&mut text, Some(300_000), true, 130_900, LastUse::Pin(32)).unwrap();
    auris_shell::unused(
        &mut text,
        Some(86_400_000),
        false,
        90_061_000,
        LastUse::Other("the program"),
    )
    .unwrap();
    assert_eq!(
        text,
        "last use   0 s ago, the cable
by itself  light, after 5 min 0 s without use
last use   2 min 10 s ago, GPIO 32
by itself  deep, after 1 d 0 h 0 min 0 s without use
last use   1 d 1 h 1 min 1 s ago, the program
"
    );
}
