//! Both ways into the shell, over a line that loses, damages, doubles and cuts what goes over it.

use auris_link::{Reader, Receiver, encode, room};
use auris_shell::{
    Activity, BUFFER, Device, MAX_FRAME, MAX_LINE, Refusal, Reply, Request, Shell, State, Thread,
};

struct Chip {
    version: Option<([u16; 3], State)>,
    /// How often the command `threads` ran.
    runs: usize,
    count: usize,
}

impl Device for Chip {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        self.version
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
                },
            );
        }
    }
}

/// A device whose one reader has a shell behind it.
struct Running {
    reader: Reader<BUFFER>,
    shell: Shell,
    chip: Chip,
}

impl Running {
    fn new() -> Self {
        Self {
            reader: Reader::new(),
            shell: Shell::new("lamp"),
            chip: Chip {
                version: Some(([0, 3, 0], State::Confirmed)),
                runs: 0,
                count: 3,
            },
        }
    }

    /// Returns what the device sends.
    fn send(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut sent = Vec::new();
        for &byte in bytes {
            if let Some(input) = self.reader.take(byte) {
                self.shell.take(&input, &mut self.chip, &mut |bytes| {
                    assert!((1..=MAX_FRAME).contains(&bytes.len()));
                    sent.extend(bytes);
                });
            }
        }
        sent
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
    Command(String, String),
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
            } => {
                assert_eq!((app, arguments), ("", ""));
                Answer::Command(name.into(), help.into())
            }
            Reply::Output { at, text } => {
                Answer::Output(at, String::from_utf8(text.to_vec()).unwrap())
            }
            Reply::Ended { length, problem } => Answer::Ended(length, problem.map(Into::into)),
            Reply::Refused(why) => Answer::Refused(why),
        });
    }
    found
}

/// The text of a command that worked, if nothing of it is missing.
fn output(answers: &[Answer]) -> String {
    let (end, parts) = answers.split_last().unwrap();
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

const THREADS: &str = " #  NAME              PRIORITY  STATE    MOST STACK USED
 0  panel                    7  waiting  1,204 of 4,096
 1  console                  2  running  940 of 4,096
 2  a thread with a long name        31  ready    101,600 of 104,848
";
const HELP: &str = "help     Lists the commands
threads  Lists the threads, and how deep their stacks went
version  Says which version runs, and if it is on trial
";

#[test]
fn a_program_on_the_computer_runs_commands() {
    let mut device = Running::new();
    assert_eq!(
        device.ask(1, Request::Open { session: 1 }),
        [Answer::Opened(1, State::Confirmed, 3, "lamp".into())]
    );
    let mut names = Vec::new();
    for command in 0..3 {
        match &device.ask(2, Request::List { command })[..] {
            [Answer::Command(name, help)] => names.push(format!("{name:<8} {help}\n")),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(names.concat(), HELP);
    let none = [Answer::Refused(Refusal::Unknown)];
    assert_eq!(device.ask(2, Request::List { command: 3 }), none);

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
    let failed = [Answer::Ended(0, Some(problem.into()))];
    assert_eq!(device.run(7, "version"), failed);
    // Its end can be asked for again too.
    device.chip.version = Some(([0, 3, 0], State::Confirmed));
    assert_eq!(device.run(7, "version"), failed);
}

/// The place in the output counts on from 0 after 65,535.
#[test]
fn a_long_output_comes_whole() {
    let mut device = Running::opened();
    device.chip.count = 3000;
    let text = output(&device.run(1, "threads"));
    assert!(text.len() > 2 * 65536);
    assert_eq!(text.lines().count(), 3001);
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
    let line = "threads";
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
            assert!(device.chip.runs <= 1, "{n}");
            let end = device.run(9, line).pop().unwrap();
            assert!(matches!(end, Answer::Ended(_, None)), "{n}: {end:?}");
            assert_eq!(device.chip.runs, 1, "{n}");

            let mut device = Running::opened();
            device.type_in(before);
            device.send(bytes);
            let runs = device.chip.runs;
            assert!(runs <= 1, "{n}");
            device.reader.quiet();
            // The line that was there may be lost, but then it says so. The next one works.
            device.type_in("ads\r");
            assert_eq!(device.chip.runs, runs, "{n} made a line of two halves");
            let text = device.type_in("\rthreads\r");
            assert!(text.contains("1,204 of 4,096"), "{n}: {text}");
            assert_eq!(device.chip.runs, runs + 1, "{n}");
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
    let arguments = "help me\r\nthis command takes no arguments\r\nlamp> ";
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
    let cut = device.reader.lost().unwrap();
    device.shell.take(&cut, &mut device.chip, &mut |_| ());
    assert_eq!(device.type_in("eads\r"), "");
    device.reader.quiet();
    let text = device.type_in("threads\r");
    assert!(text.contains("some of this line got lost"), "{text}");
    assert_eq!(device.chip.runs, 1);
    device.type_in("threads\r");
    assert_eq!(device.chip.runs, 2);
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
    Shell::new("a name that has more than 32 characters");
}

#[test]
fn a_mark_is_found() {
    let mark = b"\x01AurisShell\x01\x01";
    let image = |parts: &[&[u8]]| auris_shell::is_in_image(&parts.concat());
    assert!(image(&[b"code", mark, b"more"]));
    // Also at both ends, and with a kind that does not exist yet.
    assert!(image(&[mark]) && image(&[b"code", &mark[..12]]));
    assert!(!image(&[b"code", &mark[..11], b"more"]) && !image(&[]));
}
