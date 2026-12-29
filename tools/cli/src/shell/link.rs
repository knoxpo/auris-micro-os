//! The computer's side of `auris-shell`. It asks, asks again if no answer comes, and keeps the text of the
//! program apart from the answers.
//!
//! No command may run twice. So each one gets a session of its own: the device knows that session only
//! until it restarts, and runs one number of it once. A frame that comes once more, or late, runs nothing.
//!
//! The shell of a release wants a signature for each command, and another one to sign in. So there one session
//! goes on for the commands of half a minute. Its numbers only rise, and the device runs none twice. A signed
//! command that did not arrive is good until its session ends. So [`Link::leave`] ends the session, and after a
//! minute the device does that by itself.

use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    io, mem,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

use auris_link::{Receiver, encode};
use auris_shell::{
    ADDRESS_LEN, MAX_FRAME, MAX_LINE, MAX_TO_SIGN, RANDOM_LEN, Refusal, Reply, Request,
    SIGNED_BUFFER, State, ToSign,
};

use crate::{
    monitor,
    ota::key::{self, PrivateKey},
    output::Failure,
    serial::Serial,
};

/// How often each request is sent, and how long to wait for an answer.
const OPEN: (u32, Duration) = (8, Duration::from_millis(1000));
/// The device checks the signature first, which takes 0.2 seconds.
const SIGN_IN: (u32, Duration) = (6, Duration::from_millis(1500));
const LIST: (u32, Duration) = (5, Duration::from_millis(1000));
const RUN: (u32, Duration) = (10, Duration::from_millis(1500));
/// How often to ask for the end of a command that has started. It answers after that end, however long the
/// command takes, or says that it does not know it any more, if it has restarted.
const STARTED: Duration = Duration::from_millis(3000);
/// The rest of a frame does not come any more after this long.
const QUIET: Duration = Duration::from_millis(1000);
/// Bytes that arrive while the port gets its speed are damaged. A frame can lose its zero bytes with that, and a
/// text can get some. Seen on an ESP32. So nothing counts that arrives in this time after opening.
const SETTLES: Duration = Duration::from_millis(100);
/// The rest of a frame that had begun before the cable was opened is there after this long.
const REST: Duration = Duration::from_millis(250);
/// A command that starts later than this gets a session of its own. The device ends each one after
/// [`auris_shell::LONGEST_SESSION`], and until then there is still time to open it again and to send the command
/// as often as `RUN` says.
const SIGNED_IN: Duration = Duration::from_secs(30);
/// To end a session, and how long to wait for the answer to that.
const LEAVE: (u32, Duration) = (3, Duration::from_millis(250));
/// Behind this number, a new session starts. The numbers of one must not start again.
const LAST_NUMBER: u16 = 60_000;
/// How often to sign in anew, if the device has restarted in between.
const AGAIN: u32 = 3;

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
    /// Nobody could sign in. This says why. No command was sent.
    Locked(String),
    /// The device did not take the signature of a command. An earlier try may have run, and what says this may
    /// also be something between the device and here.
    NotTaken,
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
    /// With the device that asks for it, and the line to run after that.
    SignIn(Box<Locked>, Option<String>),
    List(u8),
    Run {
        line: String,
        /// The place in the output that comes next.
        next: u16,
        /// The device has said so.
        has_started: bool,
    },
}

/// A session with a shell that wants signatures.
#[derive(Clone)]
struct Locked {
    session: u32,
    address: [u8; ADDRESS_LEN],
    random: [u8; RANDOM_LEN],
    /// The number of commands is not known before somebody has signed in.
    device: Device,
    /// When this side asked for it first. So the device has opened it later than that.
    opened: Instant,
}

struct Asked {
    step: Step,
    number: u16,
    /// The frame, which is the same each time.
    bytes: Vec<u8>,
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
    /// The file of the key, if somebody has named one.
    key_file: Option<PathBuf>,
    /// With the name of the program that it belongs to.
    key: Option<(String, PrivateKey)>,
    /// Where somebody has signed in.
    signed_in: Option<Box<Locked>>,
    /// When the session was asked for first.
    opened: Instant,
    /// The device may still have a session that somebody has signed in to.
    has_signed: bool,
    /// The session was ended, and there is no new one yet.
    is_left: bool,
    /// Nobody waits for a command any more that has started, so the device may not answer.
    may_run: bool,
    /// How often the device forgot the session while somebody signed in.
    again: u32,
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
    /// `key_file` signs, if the device asks for it. Without one, it is the key with the name of the program.
    pub fn open_port(port: &Path, key_file: Option<PathBuf>) -> Result<Self, Failure> {
        let mut serial = Serial::open(port)?;
        let failed = |e: io::Error| monitor::lost(port, &e);
        serial.release().map_err(failed)?;
        sleep(SETTLES);
        let mut heard = false;
        let mut bytes = [0; 4096];
        // At most what can have arrived. A program may print without an end.
        for _ in 0..16 {
            match serial.read(&mut bytes).map_err(failed)? {
                0 => break,
                _ => heard = true,
            }
        }
        Ok(Self {
            serial,
            port: port.to_owned(),
            splitter: Splitter::default(),
            session: 0,
            // Answers to an earlier `auris` may still arrive, so the numbers do not start the same.
            number: random() as u16 % (LAST_NUMBER / 2),
            asked: None,
            key_file,
            key: None,
            signed_in: None,
            opened: Instant::now(),
            has_signed: false,
            is_left: false,
            may_run: false,
            again: 0,
            heard,
        })
    }

    /// Asks who is there.
    pub fn open(&mut self) -> Result<(), Failure> {
        self.start(None)
    }

    /// Runs this line, in a new session. It has to pass [`check`].
    pub fn run(&mut self, line: &str) -> Result<(), Failure> {
        self.start(Some(line.to_owned()))
    }

    fn start(&mut self, line: Option<String>) -> Result<(), Failure> {
        self.again = 0;
        let good = |open: &Locked| open.opened.elapsed() < SIGNED_IN && self.number < LAST_NUMBER;
        if !self.signed_in.as_deref().is_some_and(good) {
            self.new_session();
        }
        self.ask(Step::Open(line))
    }

    fn new_session(&mut self) {
        self.signed_in = None;
        self.opened = Instant::now();
        self.session = random() as u32;
        if self.number >= LAST_NUMBER {
            self.number = random() as u16 % (LAST_NUMBER / 2);
        }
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
        let end = match self.asked.take().map(|asked| asked.step) {
            Some(Step::Run { has_started, .. }) if has_started => End::Running,
            Some(Step::Run { .. }) => End::Unknown,
            _ => return End::Silent,
        };
        self.may_run = end == End::Running;
        // The device may not have got it, and then nobody else may send it later.
        self.end_session();
        end
    }

    /// Whether [`Link::list`] can get an answer.
    pub fn has_session(&self) -> bool {
        !self.is_left
    }

    /// Ends the session, because nobody needs it any more. It waits a moment for the device. If that does not
    /// answer, there is nothing more to do: the session ends there by itself.
    pub fn leave(&mut self) {
        self.give_up();
        let (tries, wait) = LEAVE;
        for _ in 0..tries {
            let Some(number) = self.end_session() else {
                return;
            };
            if self.may_run {
                return;
            }
            let start = Instant::now();
            while start.elapsed() < wait {
                match self.answers(number) {
                    Some(false) => sleep(Duration::from_millis(2)),
                    Some(true) => {
                        self.has_signed = false;
                        return;
                    }
                    None => return,
                }
            }
        }
    }

    /// Opens a session that nobody will sign in to, which ends the one before. Returns the number of the request,
    /// or nothing if there was nothing to end, or the cable is gone.
    fn end_session(&mut self) -> Option<u16> {
        if !self.has_signed {
            return None;
        }
        self.new_session();
        self.is_left = true;
        self.number += 1;
        let session = self.session;
        let request = Request::Open { session };
        let mut buffer = [0; SIGNED_BUFFER];
        let bytes = encode(&mut buffer, request.kind(), self.number, |to| {
            request.write(to)
        });
        let bytes = bytes.expect("there is room for it");
        self.serial.write(bytes).ok()?;
        Some(self.number)
    }

    /// Whether the answer to this request is there now. Nothing if the cable is gone. All else is dropped.
    fn answers(&mut self, number: u16) -> Option<bool> {
        let mut bytes = [0; 4096];
        let count = self.serial.read(&mut bytes).ok()?;
        let mut pieces = Vec::new();
        self.splitter.take(&bytes[..count], &mut pieces);
        Some(pieces.iter().any(|piece| match piece {
            Piece::Text(_) => false,
            Piece::Frame(bytes) => {
                let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
                bytes.iter().for_each(|&byte| _ = receiver.take(byte));
                receiver.take(0).is_some_and(|f| f.number == number)
            }
        }))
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
        let (session, number) = (self.session, self.number);
        let signature;
        let request = match &step {
            Step::Open(_) => Request::Open { session },
            Step::List(command) => Request::List { command: *command },
            Step::SignIn(open, _) => {
                self.has_signed = true;
                let key = self.key(&open.device.name)?;
                signature = open.sign(number, None, key);
                let (key, signature) = (key.id, &signature);
                Request::SignIn {
                    session,
                    key,
                    signature,
                }
            }
            Step::Run { line, .. } => match self.signed_in.clone() {
                None => Request::Run { session, line },
                Some(open) => {
                    signature = open.sign(number, Some(line), self.key(&open.device.name)?);
                    let signature = &signature;
                    Request::SignedRun {
                        session,
                        signature,
                        line,
                    }
                }
            },
        };
        let mut buffer = [0; SIGNED_BUFFER];
        let bytes = encode(&mut buffer, request.kind(), number, |to| request.write(to))
            .expect("the line was checked")
            .to_vec();
        self.asked = Some(Asked {
            step,
            number,
            bytes,
            tries: 0,
            since: Instant::now(),
        });
        self.send()
    }

    fn send(&mut self) -> Result<(), Failure> {
        let Some(asked) = &mut self.asked else {
            return Ok(());
        };
        asked.tries += 1;
        asked.since = Instant::now();
        let written = self.serial.write(&asked.bytes);
        written.map_err(|e: io::Error| monitor::lost(&self.port, &e))
    }

    /// The key for the program with this name. Read once.
    fn key(&mut self, name: &str) -> Result<&PrivateKey, Failure> {
        if self.key.as_ref().is_none_or(|(owner, _)| owner != name) {
            let key = read_key(self.key_file.as_deref(), name)?;
            self.key = Some((name.to_owned(), key));
        }
        Ok(&self.key.as_ref().expect("it is there now").1)
    }

    /// Goes on once a session is open and, if the device wants that, signed in to.
    fn is_open(
        &mut self,
        device: Device,
        line: Option<String>,
        events: &mut Vec<Event>,
    ) -> Result<(), Failure> {
        self.is_left = false;
        self.may_run = false;
        events.push(Event::Opened(device));
        match line {
            Some(line) => self.ask(Step::Run {
                line,
                next: 0,
                has_started: false,
            }),
            None => {
                self.asked = None;
                Ok(())
            }
        }
    }

    /// Nobody can sign in.
    fn locked(&mut self, why: impl Into<String>, events: &mut Vec<Event>) {
        self.asked = None;
        self.signed_in = None;
        events.push(Event::End(End::Locked(why.into())));
    }

    fn ask_again(&mut self, events: &mut Vec<Event>) -> Result<(), Failure> {
        let Some(asked) = &self.asked else {
            return Ok(());
        };
        let (tries, wait) = match asked.step {
            Step::Open(_) => OPEN,
            Step::SignIn(..) => SIGN_IN,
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
                    version,
                    state,
                    commands,
                    name,
                },
            ) if session == self.session => {
                let line = line.take();
                let device = Device {
                    name: name.to_owned(),
                    commands,
                    version: describe(version, state),
                };
                self.signed_in = None;
                self.has_signed = false;
                self.is_open(device, line, events)?;
            }
            (
                Step::Open(line),
                Reply::Locked {
                    session,
                    version,
                    state,
                    address,
                    random,
                    name,
                },
            ) if session == self.session => {
                let line = line.take();
                let version = describe(version, state);
                if let Some(open) = &mut self.signed_in
                    && (open.address, open.random) == (*address, *random)
                    && open.device.name == name
                {
                    // The version can be confirmed by now.
                    open.device.version = version;
                    let device = open.device.clone();
                    return self.is_open(device, line, events);
                }
                // With that, the device has forgotten the one before.
                self.signed_in = None;
                self.has_signed = false;
                let open = Locked {
                    session,
                    address: *address,
                    random: *random,
                    device: Device {
                        name: name.to_owned(),
                        commands: 0,
                        version,
                    },
                    opened: self.opened,
                };
                if let Err(e) = self.key(name) {
                    self.locked(e.message(), events);
                    return Ok(());
                }
                self.ask(Step::SignIn(Box::new(open), line))?;
            }
            (Step::Open(_), Reply::Refused(Refusal::NoRandom)) => {
                self.locked(NO_RANDOM, events);
            }
            (Step::SignIn(open, line), Reply::SignedIn { commands }) => {
                let line = line.take();
                let mut open = open.clone();
                open.device.commands = commands;
                let device = open.device.clone();
                self.signed_in = Some(open);
                self.is_open(device, line, events)?;
            }
            // It has restarted since, or another program talks to it. No command was sent yet.
            (Step::SignIn(_, line), Reply::Refused(Refusal::NoSession)) if self.again < AGAIN => {
                let line = line.take();
                self.again += 1;
                self.new_session();
                self.ask(Step::Open(line))?;
            }
            (Step::SignIn(open, _), Reply::Refused(why)) => {
                let why = match why {
                    Refusal::Signature => format!(
                        "the device does not take this key for its shell. Its public half has to be among the `keys` of `shell::Access` with the ID {}, and not among the keys for updates. The device is {}",
                        self.key.as_ref().map_or(0, |(_, key)| key.id),
                        open.device.name
                    ),
                    _ => "the device forgets again and again that somebody wants to sign in. Perhaps it keeps restarting, or another program talks to it".into(),
                };
                self.locked(why, events);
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
                    Refusal::NotSignedIn | Refusal::Signature | Refusal::NoRandom => End::NotTaken,
                }));
                self.asked = None;
                if !matches!(why, Refusal::Unknown | Refusal::Arguments) {
                    self.signed_in = None;
                    self.end_session();
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Locked {
    /// Signs this line, or signs in.
    fn sign(&self, number: u16, line: Option<&str>, key: &PrivateKey) -> [u8; 64] {
        let what = ToSign {
            key: key.id,
            address: &self.address,
            random: &self.random,
            session: self.session,
            number,
            name: &self.device.name,
            line,
        };
        let mut buffer = [0; MAX_TO_SIGN];
        key.sign(what.write(&mut buffer).expect("both were checked"))
    }
}

const NO_RANDOM: &str = "nobody can sign in, because the device has no random numbers. Something else in the program holds the ADC, which makes them while the radio is off";

/// The key that signs for the shell of a program with this name. The name comes from the device.
fn read_key(file: Option<&Path>, name: &str) -> Result<PrivateKey, Failure> {
    if let Some(file) = file {
        return PrivateKey::read(file);
    }
    let own = format!("{name}-shell");
    let file = match key::check_name(&own) {
        Ok(()) => key::default_file(&own)?,
        Err(_) => {
            return Err(Failure::failed(
                "the shell of this device asks for a signature. `--key <file>` names the key, because no key can be called like this program",
            ));
        }
    };
    if !file.exists() {
        return Err(Failure::failed(format!(
            "the shell of this device asks for a signature, and there is no key {}. `auris ota key {own} --id 2` makes one. Its public half has to be among the `keys` of `shell::Access` before the release is built. `--key` names another file",
            file.display()
        )));
    }
    PrivateKey::read(&file)
}

fn describe([major, minor, patch]: [u16; 3], state: State) -> String {
    let number = format!("{major}.{minor}.{patch}");
    match state {
        State::Confirmed => format!("{number}, confirmed"),
        State::OnTrial => format!("{number}, on trial"),
        State::Unknown if (major, minor, patch) == (0, 0, 0) => "of an unknown version".into(),
        State::Unknown => number,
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
///
/// Somebody can open the cable in the middle of a frame. So the first bytes wait until it is clear what they
/// are. The first zero byte either ends that frame, and then they are no text, or starts one. A program that
/// prints a zero byte of its own there loses what it printed before that, which is less than a frame.
struct Splitter {
    /// What came before the first zero byte, and when the first of it came, while that is not clear.
    first: Option<(Vec<u8>, Option<Instant>)>,
    /// What came since the last zero byte, if that can still be a frame.
    frame: Option<Vec<u8>>,
    last: Option<Instant>,
}

impl Default for Splitter {
    fn default() -> Self {
        Self {
            first: Some((Vec::new(), None)),
            frame: None,
            last: None,
        }
    }
}

impl Splitter {
    fn take(&mut self, bytes: &[u8], pieces: &mut Vec<Piece>) {
        if bytes.is_empty() {
            // Only if nothing is there. A busy computer can be late, although the rest has arrived long ago.
            if let Some((_, Some(since))) = self.first
                && self.frame.is_none()
                && since.elapsed() > REST
            {
                self.first_is_text(pieces);
            }
            if self.last.is_some_and(|last| last.elapsed() > QUIET) {
                self.end(pieces);
            }
            return;
        }
        self.last = Some(Instant::now());
        let mut text = Vec::new();
        for &byte in bytes {
            if let Some((first, since)) = &mut self.first {
                match &self.frame {
                    None if byte != 0 => {
                        since.get_or_insert_with(Instant::now);
                        first.push(byte);
                        // No frame is that long.
                        if first.len() > MAX_FRAME {
                            self.first_is_text(pieces);
                        }
                        continue;
                    }
                    None => {}
                    // Another zero, or no version in the second place: the zero before was an end.
                    Some(frame) if byte == 0 || frame.len() == 1 && byte != 1 => self.first = None,
                    Some(frame) if frame.len() == 1 => self.first_is_text(pieces),
                    Some(_) => {}
                }
            }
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

    fn first_is_text(&mut self, pieces: &mut Vec<Piece>) {
        if let Some((first, _)) = self.first.take()
            && !first.is_empty()
        {
            pieces.push(Piece::Text(first));
        }
    }

    /// Nobody sends any more, so this is no frame.
    fn end(&mut self, pieces: &mut Vec<Piece>) {
        if let Some(rest) = self.frame.take() {
            // The rest of a frame comes at once. So a zero byte with nothing behind it was an end.
            self.first = None;
            if rest.len() == 1 {
                pieces.push(Piece::Text(rest));
            }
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
        // Zero bytes of the program itself hide nothing, once a frame was there.
        let zeros = split(&[&one[..], b"a\0bcd\0\0efg\n"].concat(), 1);
        assert_eq!(zeros, (b"abcdefg\n".to_vec(), 1));
    }

    /// `auris shell` can open the cable at any moment, also while the log sends a frame.
    #[test]
    fn the_rest_of_a_frame_from_before_is_no_text() {
        let (one, two) = (frame(146), frame(147));
        for at in 1..one.len() {
            let text = [&one[at..], b"running\n", &two, b"after\n"].concat();
            let next = [&one[at..], &two, b"after\n"].concat();
            for step in [1, 2, 3, 7, text.len()] {
                let expected = (b"running\nafter\n".to_vec(), 1);
                assert_eq!(split(&text, step), expected, "{at}, {step}");
                let expected = (b"after\n".to_vec(), 1);
                assert_eq!(split(&next, step), expected, "{at}, {step}");
            }
        }
    }

    #[test]
    fn the_rest_of_a_frame_is_no_text_if_nothing_follows() {
        let mut splitter = Splitter::default();
        let mut pieces = Vec::new();
        splitter.take(b"3*\0", &mut pieces);
        sleep(QUIET + Duration::from_millis(10));
        splitter.take(b"", &mut pieces);
        splitter.take(b"", &mut pieces);
        assert_eq!(pieces, []);
        splitter.take(b"after\n", &mut pieces);
        assert_eq!(pieces, [Piece::Text(b"after\n".to_vec())]);
    }

    /// Without any frame, the text comes after a moment, or as soon as it is longer than a frame.
    #[test]
    fn text_does_not_wait_for_a_frame() {
        let mut splitter = Splitter::default();
        let mut pieces = Vec::new();
        splitter.take(b"running", &mut pieces);
        splitter.take(b"", &mut pieces);
        assert_eq!(pieces, []);
        sleep(REST + Duration::from_millis(10));
        splitter.take(b"", &mut pieces);
        splitter.take(b" on", &mut pieces);
        let expected = [&b"running"[..], b" on"].map(|text| Piece::Text(text.to_vec()));
        assert_eq!(pieces, expected);

        let long = [b'x'; MAX_FRAME + 5];
        assert_eq!(split(&long, 3), (long.to_vec(), 0));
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
