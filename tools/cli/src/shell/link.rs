//! The computer's side of `auris-shell`. It asks, asks again if no answer comes, and keeps the text of the
//! program apart from the answers.
//!
//! No command may run twice. So each one gets a session of its own: the device knows that session only
//! until it restarts, and runs one number of it once. A frame that comes once more, or late, runs nothing.

use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    io, mem,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use auris_link::{Receiver, encode, room};
use auris_shell::{MAX_FRAME, MAX_LINE, Refusal, Reply, Request, State};

use crate::{monitor, output::Failure, serial::Serial};

/// How often each request is sent, and how long to wait for an answer.
const OPEN: (u32, Duration) = (8, Duration::from_millis(1000));
const LIST: (u32, Duration) = (5, Duration::from_millis(1000));
const RUN: (u32, Duration) = (10, Duration::from_millis(1500));
/// How often to ask for the end of a command that has started. It answers after that end, however long the
/// command takes, or says that it does not know it any more, if it has restarted.
const STARTED: Duration = Duration::from_millis(3000);
/// The rest of a frame does not come any more after this long.
const QUIET: Duration = Duration::from_millis(1000);

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// What the program printed.
    Program(Vec<u8>),
    /// What the command printed.
    Output(Vec<u8>),
    /// This many bytes of the output got lost here.
    Missing(usize),
    Opened(Device),
    /// The answer to [`Link::list`].
    Listed(Option<Command>),
    /// The answer to [`Link::open`] and [`Link::run`], unless `open` got its device.
    End(End),
}

/// How a command ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Worked,
    /// It ran, and says this.
    Failed(String),
    UnknownCommand,
    WrongArguments,
    /// No shell answers. No command was sent.
    Silent,
    /// The command was sent, and may have run or not.
    Unknown,
    /// It has started, and nobody waits for it any more.
    Running,
    /// It has started, and the device does not know it any more.
    Forgotten,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub commands: u8,
    /// Such as `0.3.0, confirmed`.
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Empty if somebody types no app in front of the name.
    pub app: String,
    pub name: String,
    pub arguments: String,
    pub help: String,
}

impl Command {
    /// What somebody types, without the arguments.
    pub fn call(&self) -> String {
        match self.app.as_str() {
            "" => self.name.clone(),
            app => format!("{app} {}", self.name),
        }
    }
}

enum Step {
    /// With the line to run after that.
    Open(Option<String>),
    List(u8),
    Run {
        line: String,
        /// The place in the output that comes next.
        next: u16,
        /// The device has said so.
        has_started: bool,
    },
}

struct Asked {
    step: Step,
    number: u16,
    tries: u32,
    since: Instant,
}

pub struct Link {
    serial: Serial,
    port: PathBuf,
    splitter: Splitter,
    session: u32,
    number: u16,
    asked: Option<Asked>,
    /// Whether anything ever arrived.
    pub heard: bool,
}

/// Fails for a line that no device takes. So nobody sees half of a line run.
pub fn check(line: &str) -> Result<(), &'static str> {
    if line.len() > MAX_LINE {
        return Err("a command has at most 120 characters");
    }
    let good = |byte: u8| byte == b' ' || byte.is_ascii_graphic();
    if !line.bytes().all(good) {
        return Err("a command has only ASCII characters");
    }
    Ok(())
}

impl Link {
    pub fn open_port(port: &Path) -> Result<Self, Failure> {
        let serial = Serial::open(port)?;
        serial.release().map_err(|e| monitor::lost(port, &e))?;
        Ok(Self {
            serial,
            port: port.to_owned(),
            splitter: Splitter::default(),
            session: 0,
            // Answers to an earlier `auris` may still arrive, so the numbers do not start the same.
            number: random() as u16,
            asked: None,
            heard: false,
        })
    }

    /// Asks who is there.
    pub fn open(&mut self) -> Result<(), Failure> {
        self.session = random() as u32;
        self.ask(Step::Open(None))
    }

    /// Runs this line, in a new session. It has to pass [`check`].
    pub fn run(&mut self, line: &str) -> Result<(), Failure> {
        self.session = random() as u32;
        self.ask(Step::Open(Some(line.to_owned())))
    }

    pub fn list(&mut self, command: u8) -> Result<(), Failure> {
        self.ask(Step::List(command))
    }

    /// Whether an answer is still to come.
    pub fn is_busy(&self) -> bool {
        self.asked.is_some()
    }

    /// Whether a command has started, and not ended yet.
    pub fn is_running(&self) -> bool {
        let step = self.asked.as_ref().map(|asked| &asked.step);
        matches!(
            step,
            Some(Step::Run {
                has_started: true,
                ..
            })
        )
    }

    /// Waits for no answer any more. Returns how the command ends with that.
    pub fn give_up(&mut self) -> End {
        match self.asked.take().map(|asked| asked.step) {
            Some(Step::Run { has_started, .. }) if has_started => End::Running,
            Some(Step::Run { .. }) => End::Unknown,
            _ => End::Silent,
        }
    }

    /// Takes what has arrived. It does not wait.
    pub fn poll(&mut self) -> Result<Vec<Event>, Failure> {
        let mut events = Vec::new();
        let mut bytes = [0; 4096];
        let count = match self.serial.read(&mut bytes) {
            Ok(count) => count,
            Err(e) => return Err(monitor::lost(&self.port, &e)),
        };
        self.heard |= count > 0;
        let mut pieces = Vec::new();
        self.splitter.take(&bytes[..count], &mut pieces);
        for piece in pieces {
            match piece {
                Piece::Text(text) => events.push(Event::Program(text)),
                Piece::Frame(frame) => self.answer(&frame, &mut events)?,
            }
        }
        self.ask_again(&mut events)?;
        Ok(events)
    }

    fn ask(&mut self, step: Step) -> Result<(), Failure> {
        self.number = self.number.wrapping_add(1);
        self.asked = Some(Asked {
            step,
            number: self.number,
            tries: 0,
            since: Instant::now(),
        });
        self.send()
    }

    fn send(&mut self) -> Result<(), Failure> {
        let Some(asked) = &mut self.asked else {
            return Ok(());
        };
        let session = self.session;
        let request = match &asked.step {
            Step::Open(_) => Request::Open { session },
            Step::List(command) => Request::List { command: *command },
            Step::Run { line, .. } => Request::Run { session, line },
        };
        let mut buffer = [0; room(4 + MAX_LINE)];
        let bytes = encode(&mut buffer, request.kind(), asked.number, |to| {
            request.write(to);
        })
        .expect("the line was checked");
        asked.tries += 1;
        asked.since = Instant::now();
        let written = self.serial.write(bytes);
        written.map_err(|e: io::Error| monitor::lost(&self.port, &e))
    }

    fn ask_again(&mut self, events: &mut Vec<Event>) -> Result<(), Failure> {
        let Some(asked) = &self.asked else {
            return Ok(());
        };
        let (tries, wait) = match asked.step {
            Step::Open(_) => OPEN,
            Step::List(_) => LIST,
            Step::Run {
                has_started: true, ..
            } => (u32::MAX, STARTED),
            Step::Run { .. } => RUN,
        };
        if asked.since.elapsed() < wait {
            return Ok(());
        }
        if asked.tries < tries {
            return self.send();
        }
        events.push(match asked.step {
            Step::List(_) => Event::Listed(None),
            _ => Event::End(self.give_up()),
        });
        self.asked = None;
        Ok(())
    }

    /// Takes a whole frame. One that answers nothing which was asked is late, or of an update.
    fn answer(&mut self, bytes: &[u8], events: &mut Vec<Event>) -> Result<(), Failure> {
        let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
        bytes.iter().for_each(|&byte| _ = receiver.take(byte));
        let Some(frame) = receiver.take(0) else {
            return Ok(());
        };
        let Some(asked) = self.asked.as_mut().filter(|a| a.number == frame.number) else {
            return Ok(());
        };
        let Some(reply) = Reply::read(&frame) else {
            return Ok(());
        };
        match (&mut asked.step, reply) {
            (
                Step::Open(line),
                Reply::Opened {
                    session,
                    version: [major, minor, patch],
                    state,
                    commands,
                    name,
                },
            ) if session == self.session => {
                let number = format!("{major}.{minor}.{patch}");
                let version = match state {
                    State::Confirmed => format!("{number}, confirmed"),
                    State::OnTrial => format!("{number}, on trial"),
                    State::Unknown if (major, minor, patch) == (0, 0, 0) => {
                        "of an unknown version".into()
                    }
                    State::Unknown => number,
                };
                events.push(Event::Opened(Device {
                    name: name.to_owned(),
                    commands,
                    version,
                }));
                match line.take() {
                    Some(line) => self.ask(Step::Run {
                        line,
                        next: 0,
                        has_started: false,
                    })?,
                    None => self.asked = None,
                }
            }
            (
                Step::List(_),
                Reply::Command {
                    app,
                    name,
                    arguments,
                    help,
                },
            ) => {
                events.push(Event::Listed(Some(Command {
                    app: app.to_owned(),
                    name: name.to_owned(),
                    arguments: arguments.to_owned(),
                    help: help.to_owned(),
                })));
                self.asked = None;
            }
            (Step::List(_), Reply::Refused(_)) => {
                events.push(Event::Listed(None));
                self.asked = None;
            }
            (Step::Run { has_started, .. }, Reply::Started) => {
                *has_started = true;
                asked.since = Instant::now();
            }
            (Step::Run { next, .. }, Reply::Output { at, text }) => {
                // One that is behind came twice.
                let ahead = at.wrapping_sub(*next) as i16;
                if ahead > 0 {
                    events.push(Event::Missing(ahead as usize));
                }
                if ahead >= 0 {
                    // Only something new shows that the command still runs.
                    asked.since = Instant::now();
                    *next = at.wrapping_add(text.len() as u16);
                    events.push(Event::Output(text.to_owned()));
                }
            }
            (Step::Run { next, .. }, Reply::Ended { length, problem }) => {
                let missing = length.wrapping_sub(*next);
                if missing > 0 {
                    events.push(Event::Missing(missing.into()));
                }
                events.push(Event::End(match problem {
                    None => End::Worked,
                    Some(problem) => End::Failed(problem.to_owned()),
                }));
                self.asked = None;
            }
            (Step::Run { has_started, .. }, Reply::Refused(why)) => {
                events.push(Event::End(match why {
                    Refusal::Unknown => End::UnknownCommand,
                    Refusal::Arguments => End::WrongArguments,
                    // It opened this session a moment ago. So it has restarted since, or another program
                    // talks to it. An earlier try may have run.
                    Refusal::NoSession | Refusal::TooLate if *has_started => End::Forgotten,
                    Refusal::NoSession | Refusal::TooLate => End::Unknown,
                }));
                self.asked = None;
            }
            _ => {}
        }
        Ok(())
    }
}

/// Differs in each run and each call. Nothing secret depends on it.
fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

#[derive(Debug, PartialEq, Eq)]
enum Piece {
    Text(Vec<u8>),
    /// What was between two zero bytes. Nobody has checked it.
    Frame(Vec<u8>),
}

/// Takes the frames out of the text of the program. The device puts each frame into its send buffer at
/// once, so no text is inside of one.
///
/// The second byte of a frame is always 1, which is no text. So a zero byte that belongs to no frame
/// hides nothing. Behind a frame that was cut, up to one frame of text can be missing.
#[derive(Default)]
struct Splitter {
    /// What came since the last zero byte, if that can still be a frame.
    frame: Option<Vec<u8>>,
    last: Option<Instant>,
}

impl Splitter {
    fn take(&mut self, bytes: &[u8], pieces: &mut Vec<Piece>) {
        if bytes.is_empty() {
            if self.last.is_some_and(|last| last.elapsed() > QUIET) {
                self.end(pieces);
            }
            return;
        }
        self.last = Some(Instant::now());
        let mut text = Vec::new();
        for &byte in bytes {
            match &mut self.frame {
                None if byte == 0 => self.frame = Some(Vec::new()),
                None => text.push(byte),
                Some(frame) if byte == 0 => {
                    // Two zeros in a row: the second one can start a frame.
                    if !frame.is_empty() {
                        if !text.is_empty() {
                            pieces.push(Piece::Text(mem::take(&mut text)));
                        }
                        let frame = mem::take(frame);
                        // The end of a good one. Otherwise the zero can be the start of the next.
                        if is_whole(&frame) {
                            self.frame = None;
                        }
                        pieces.push(Piece::Frame(frame));
                    }
                }
                Some(frame) => {
                    frame.push(byte);
                    if frame.len() == 2 && byte != 1 {
                        text.append(frame);
                        self.frame = None;
                    } else if frame.len() > MAX_FRAME {
                        self.frame = None;
                    }
                }
            }
        }
        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }
    }

    /// Nobody sends any more, so this is no frame.
    fn end(&mut self, pieces: &mut Vec<Piece>) {
        if let Some(rest) = self.frame.take()
            && rest.len() == 1
        {
            pieces.push(Piece::Text(rest));
        }
    }
}

fn is_whole(frame: &[u8]) -> bool {
    let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
    frame.iter().for_each(|&byte| _ = receiver.take(byte));
    receiver.take(0).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(bytes: &[u8], step: usize) -> (Vec<u8>, usize) {
        let mut splitter = Splitter::default();
        let mut pieces = Vec::new();
        for part in bytes.chunks(step) {
            splitter.take(part, &mut pieces);
        }
        let mut text = Vec::new();
        let mut whole = 0;
        for piece in pieces {
            match piece {
                Piece::Text(more) => text.extend(more),
                Piece::Frame(frame) => whole += usize::from(is_whole(&frame)),
            }
        }
        (text, whole)
    }

    fn frame(kind: u8) -> Vec<u8> {
        let mut buffer = [0; 64];
        let bytes = encode(&mut buffer, kind, 7, |to| to.put(b"a\0b text"));
        bytes.unwrap().to_vec()
    }

    #[test]
    fn frames_come_out_of_the_text() {
        let (one, two) = (frame(146), frame(147));
        let all = [&b"before\n"[..], &one, &two, b"between\n", &one, b"after\n"].concat();
        for step in [1, 2, 3, 7, all.len()] {
            let expected = (b"before\nbetween\nafter\n".to_vec(), 3);
            assert_eq!(split(&all, step), expected, "{step}");
        }
        // Zero bytes of the program itself hide nothing.
        let zeros = split(b"a\0bcd\0\0efg\n", 1);
        assert_eq!(zeros, (b"abcdefg\n".to_vec(), 0));
    }

    /// Whatever happens to one frame, the next one and the text a little later are there.
    #[test]
    fn a_spoiled_frame_hides_no_other() {
        let good = frame(146);
        let text = "0123456789\n".repeat(20);
        for at in 0..good.len() {
            let mut spoiled = Vec::new();
            for bit in 0..8 {
                let mut changed = good.clone();
                changed[at] ^= 1 << bit;
                spoiled.push(changed);
            }
            spoiled.push(good[..at].to_vec());
            spoiled.push([&good[..at], &good[at + 1..]].concat());
            spoiled.push([&good[..at], &good[at..=at], &good[at..]].concat());
            for bytes in spoiled {
                let next = [&bytes[..], &good].concat();
                assert!(split(&next, 5).1 >= 1, "{at}: {bytes:?}");
                let all = [&bytes[..], text.as_bytes(), &good].concat();
                let (seen, whole) = split(&all, 5);
                assert!(whole >= 1, "{at}: {bytes:?}");
                let seen = String::from_utf8_lossy(&seen).into_owned();
                assert!(seen.ends_with(&text[MAX_FRAME + 11..]), "{at}: {seen}");
            }
        }
    }

    #[test]
    fn a_line_that_no_device_takes_is_not_sent() {
        let long = "x".repeat(MAX_LINE);
        for good in ["threads", "priority 1 2", &long] {
            assert_eq!(check(good), Ok(()), "{good}");
        }
        for bad in [&format!("{long}x"), "a\nb", "é", "a\tb", "\x1b[A"] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
    }
}
