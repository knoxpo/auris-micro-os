//! What the computer asks and what the device answers.
//!
//! Numbers have the lowest byte first. A message with any other length than described here is no
//! message. The kinds are none that updates use, so a program without a shell ignores them.
//!
//! | Kind | Request | Holds |
//! |---|---|---|
//! | 16 | Open | The session, 4 bytes. The computer takes a random number |
//! | 17 | List | The number of a command, 1 byte |
//! | 18 | Run | The session, 4 bytes. Then the line as it was typed, 1 to 120 visible ASCII characters and spaces |
//! | 19 | Sign in | The session, 4 bytes. The ID of the key, 4 bytes. The signature, 64 bytes |
//! | 20 | Signed run | The session, 4 bytes. The signature, 64 bytes. Then the line, as for 18 |
//!
//! | Kind | Reply | Holds |
//! |---|---|---|
//! | 144 | Opened | The session, 4 bytes. Version, 3 times 2 bytes. State, 1 byte. How many commands there are, 1 byte. Then the name as text, up to 32 |
//! | 145 | Command | The lengths of app, name and arguments, 1 byte each. Then these three and the help as text. The app is empty for a built-in command, and for those of a program that is a single app |
//! | 146 | Output | Its place in the output of this command, 2 bytes. Then 1 to 113 bytes of text |
//! | 147 | Ended | How long the output was, 2 bytes. 1 if it worked and 0 if not, 1 byte. Then the reason if it did not, as text, up to 112 |
//! | 148 | Refused | Why the command did not run, 1 byte |
//! | 149 | Signed in | How many commands there are, 1 byte |
//! | 150 | Started | Nothing. The command runs, so the device answers nothing else until it has ended |
//! | 151 | Locked | The session, version and state, as for 144. The address of the device, 6 bytes. 32 random bytes. Then the name |
//!
//! A shell that is open answers Open with 144, and one that asks for a signature with 151. The open one knows
//! no 19 and 20. The other one refuses 18. [`ToSign`](crate::ToSign) has the bytes that are signed.
//!
//! No frame of the device is longer than 126 bytes, so that it fits into the send buffer at once.
//! The place and the length of the output start again at 0 after 65,535.

use auris_link::{Frame, Writer, room};

/// The longest line that somebody can type.
pub const MAX_LINE: usize = 120;
pub const MAX_NAME: usize = 32;
/// No frame of the device is longer.
pub const MAX_FRAME: usize = 126;
/// The most text in one [`Reply::Output`].
pub const MAX_OUTPUT: usize = MAX_MESSAGE - 2;
/// The reader of the line needs this many bytes for the longest request.
pub const BUFFER: usize = room(4 + MAX_LINE);
/// The same for a shell that asks for a signature.
pub const SIGNED_BUFFER: usize = room(4 + SIGNATURE_LEN + MAX_LINE);
/// A signature: R, then S of ECDSA with P-256, each with the highest byte first.
pub const SIGNATURE_LEN: usize = 64;
/// A public key as SEC1 writes it: 4, then X and Y with the highest byte first.
pub const PUBLIC_KEY_LEN: usize = 65;
/// How many random bytes the device makes for each session.
pub const RANDOM_LEN: usize = 32;
pub const ADDRESS_LEN: usize = 6;

/// The frame adds 8 bytes, 1 for COBS and 2 zeros.
pub(crate) const MAX_MESSAGE: usize = MAX_FRAME - 11;
pub(crate) const REPLY: usize = room(MAX_MESSAGE);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    /// Starts a session, unless it is this one already.
    Open { session: u32 },
    /// Which command has this number? They start at 0.
    List { command: u8 },
    /// The number of the frame names this run. The same one again runs nothing, and gets the same end.
    Run { session: u32, line: &'a str },
    /// The number of the frame is signed too.
    SignIn {
        session: u32,
        key: u32,
        signature: &'a [u8; SIGNATURE_LEN],
    },
    /// Like `Run`, with a signature.
    SignedRun {
        session: u32,
        signature: &'a [u8; SIGNATURE_LEN],
        line: &'a str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply<'a> {
    Opened {
        session: u32,
        version: [u16; 3],
        state: State,
        commands: u8,
        name: &'a str,
    },
    Command {
        app: &'a str,
        name: &'a str,
        arguments: &'a str,
        help: &'a str,
    },
    /// Not repeated if it gets lost. The place of the next one, or the end, shows the gap.
    Output {
        at: u16,
        text: &'a [u8],
    },
    Ended {
        length: u16,
        /// None if it worked.
        problem: Option<&'a str>,
    },
    Refused(Refusal),
    /// The command runs now. It can take any time, and only its output comes meanwhile.
    Started,
    /// This session needs a signature of what is in here.
    Locked {
        session: u32,
        version: [u16; 3],
        state: State,
        address: &'a [u8; ADDRESS_LEN],
        random: &'a [u8; RANDOM_LEN],
        name: &'a str,
    },
    SignedIn {
        commands: u8,
    },
}

/// How the running version is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    Confirmed = 0,
    /// It has not confirmed yet that it works.
    OnTrial = 1,
    /// Flash does not say it, nor the version.
    Unknown = 255,
}

/// Why a command did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    /// The device does not know this session, for example after a restart, or because it was too old.
    NoSession = 1,
    /// A later command ran already.
    TooLate = 2,
    /// There is no such command.
    Unknown = 3,
    /// The command does not take these arguments.
    Arguments = 4,
    /// This needs a signature, and nobody has signed in.
    NotSignedIn = 5,
    /// The signature is wrong, or the device does not know this key.
    Signature = 6,
    /// The device has no noise source for random bytes, so nobody can sign in.
    NoRandom = 7,
}

impl Refusal {
    const ALL: [Self; 7] = [
        Self::NoSession,
        Self::TooLate,
        Self::Unknown,
        Self::Arguments,
        Self::NotSignedIn,
        Self::Signature,
        Self::NoRandom,
    ];
}

/// Whether a character may be in a line.
pub(crate) const fn is_visible(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_graphic()
}

fn text(bytes: &[u8]) -> Option<&str> {
    let all_visible = bytes.iter().all(|&b| is_visible(b));
    all_visible.then(|| str::from_utf8(bytes).ok()).flatten()
}

impl<'a> Request<'a> {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Open { .. } => 16,
            Self::List { .. } => 17,
            Self::Run { .. } => 18,
            Self::SignIn { .. } => 19,
            Self::SignedRun { .. } => 20,
        }
    }

    pub fn write(&self, to: &mut Writer) {
        match self {
            Self::Open { session } => to.put(&session.to_le_bytes()),
            Self::List { command } => to.put(&[*command]),
            Self::Run { session, line } => {
                to.put(&session.to_le_bytes());
                to.put(line.as_bytes());
            }
            Self::SignIn {
                session,
                key,
                signature,
            } => {
                to.put(&session.to_le_bytes());
                to.put(&key.to_le_bytes());
                to.put(*signature);
            }
            Self::SignedRun {
                session,
                signature,
                line,
            } => {
                to.put(&session.to_le_bytes());
                to.put(*signature);
                to.put(line.as_bytes());
            }
        }
    }

    pub fn read(frame: &Frame<'a>) -> Option<Self> {
        match (frame.kind, frame.message) {
            (16, session) => Some(Self::Open {
                session: u32::from_le_bytes(session.try_into().ok()?),
            }),
            (17, &[command]) => Some(Self::List { command }),
            (18, message) => {
                let (session, line) = message.split_first_chunk()?;
                Some(Self::Run {
                    session: u32::from_le_bytes(*session),
                    line: whole_line(line)?,
                })
            }
            _ => None,
        }
    }

    /// Reads also those that only a shell with signatures takes.
    // Apart, so that a program with an open shell does not hold it.
    pub fn read_signed(frame: &Frame<'a>) -> Option<Self> {
        if !matches!(frame.kind, 19 | 20) {
            return Self::read(frame);
        }
        let (session, rest) = frame.message.split_first_chunk()?;
        let session = u32::from_le_bytes(*session);
        if frame.kind == 19 {
            let (key, signature) = rest.split_first_chunk()?;
            return Some(Self::SignIn {
                session,
                key: u32::from_le_bytes(*key),
                signature: signature.try_into().ok()?,
            });
        }
        let (signature, line) = rest.split_first_chunk()?;
        Some(Self::SignedRun {
            session,
            signature,
            line: whole_line(line)?,
        })
    }
}

fn whole_line(line: &[u8]) -> Option<&str> {
    text(line).filter(|line| (1..=MAX_LINE).contains(&line.len()))
}

/// The start of both answers to Open.
#[inline]
fn who(session: u32, version: &[u16; 3], state: State, to: &mut Writer) {
    to.put(&session.to_le_bytes());
    for number in version {
        to.put(&number.to_le_bytes());
    }
    to.put(&[state as u8]);
}

fn read_who(message: &[u8]) -> Option<(u32, [u16; 3], State, &[u8])> {
    let (session, message) = message.split_first_chunk()?;
    let (&[a, b, c, d, e, f, state], rest) = message.split_first_chunk()?;
    let state = match state {
        0 => State::Confirmed,
        1 => State::OnTrial,
        255 => State::Unknown,
        _ => return None,
    };
    let version = [[a, b], [c, d], [e, f]].map(u16::from_le_bytes);
    Some((u32::from_le_bytes(*session), version, state, rest))
}

impl<'a> Reply<'a> {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Opened { .. } => 144,
            Self::Command { .. } => 145,
            Self::Output { .. } => 146,
            Self::Ended { .. } => 147,
            Self::Refused(_) => 148,
            Self::SignedIn { .. } => 149,
            Self::Started => 150,
            Self::Locked { .. } => 151,
        }
    }

    pub fn write(&self, to: &mut Writer) {
        match self {
            Self::SignedIn { commands } => to.put(&[*commands]),
            Self::Locked {
                session,
                version,
                state,
                address,
                random,
                name,
            } => {
                who(*session, version, *state, to);
                to.put(*address);
                to.put(*random);
                to.put(name.as_bytes());
            }
            _ => self.write_common(to),
        }
    }

    /// Writes nothing for a reply that only a shell with signatures sends.
    // Apart, so that a program with an open shell does not hold those.
    pub(crate) fn write_common(&self, to: &mut Writer) {
        match self {
            Self::Opened {
                session,
                version,
                state,
                commands,
                name,
            } => {
                who(*session, version, *state, to);
                to.put(&[*commands]);
                to.put(name.as_bytes());
            }
            Self::Command {
                app,
                name,
                arguments,
                help,
            } => {
                to.put(&[app.len() as u8, name.len() as u8, arguments.len() as u8]);
                for text in [app, name, arguments, help] {
                    to.put(text.as_bytes());
                }
            }
            Self::Output { at, text } => {
                to.put(&at.to_le_bytes());
                to.put(text);
            }
            Self::Ended { length, problem } => {
                let [low, high] = length.to_le_bytes();
                to.put(&[low, high, u8::from(problem.is_none())]);
                // A program can write anything into this, and the computer takes only this much.
                let problem = problem.unwrap_or_default().bytes();
                for byte in problem.take(MAX_MESSAGE - 3) {
                    to.put(&[if is_visible(byte) { byte } else { b'?' }]);
                }
            }
            Self::Refused(why) => to.put(&[*why as u8]),
            Self::Started | Self::SignedIn { .. } | Self::Locked { .. } => {}
        }
    }

    pub fn read(frame: &Frame<'a>) -> Option<Self> {
        if frame.message.len() > MAX_MESSAGE {
            return None;
        }
        match (frame.kind, frame.message) {
            (144, message) => {
                let (session, version, state, message) = read_who(message)?;
                let (&commands, name) = message.split_first()?;
                Some(Self::Opened {
                    session,
                    version,
                    state,
                    commands,
                    name: text(name).filter(|name| name.len() <= MAX_NAME)?,
                })
            }
            (149, &[commands]) => Some(Self::SignedIn { commands }),
            (151, message) => {
                let (session, version, state, message) = read_who(message)?;
                let (address, message) = message.split_first_chunk()?;
                let (random, name) = message.split_first_chunk()?;
                Some(Self::Locked {
                    session,
                    version,
                    state,
                    address,
                    random,
                    name: text(name).filter(|name| (1..=MAX_NAME).contains(&name.len()))?,
                })
            }
            (145, message) => {
                let (&[app, name, arguments], rest) = message.split_first_chunk()?;
                let (app, rest) = rest.split_at_checked(app.into())?;
                let (name, rest) = rest.split_at_checked(name.into())?;
                let (arguments, help) = rest.split_at_checked(arguments.into())?;
                Some(Self::Command {
                    app: text(app)?,
                    name: text(name)?,
                    arguments: text(arguments)?,
                    help: text(help)?,
                })
            }
            (146, message) => {
                let (at, text) = message.split_first_chunk()?;
                (!text.is_empty()).then_some(Self::Output {
                    at: u16::from_le_bytes(*at),
                    text,
                })
            }
            (147, &[low, high, worked, ref problem @ ..]) => Some(Self::Ended {
                length: u16::from_le_bytes([low, high]),
                problem: match worked {
                    0 => Some(text(problem)?),
                    1 if problem.is_empty() => None,
                    _ => return None,
                },
            }),
            (148, &[why]) => {
                let known = Refusal::ALL.into_iter().find(|r| *r as u8 == why);
                Some(Self::Refused(known?))
            }
            (150, []) => Some(Self::Started),
            _ => None,
        }
    }
}
