//! The text between `auris-phone` and the program that has the radio. `bridge/Lines.swift` has the other side.
//!
//! One line for each message, in ASCII, with a line feed at the end. Bytes are lowercase hex, after their number:
//!
//! | To the bridge | |
//! |---|---|
//! | `connect` | Look for the device, connect, and listen to the replies |
//! | `write 3 800a00` | Write one frame into the request |
//! | `disconnect` | |
//!
//! | From the bridge | |
//! |---|---|
//! | `ready` | It may use Bluetooth. Comes once, first |
//! | `connected 244` | The replies come from now on. The number is the longest frame |
//! | `written` | The device has confirmed the write |
//! | `reply 3 800a00` | One frame of a reply |
//! | `disconnected` | At any time, and as the answer to `disconnect` |
//! | `failed <why>` | The last order did not work |
//! | `note <text>` | Something that the person should read |
//!
//! `forget` removes the Bluetooth keys of the last device, with `done` or `failed <why>` as its answer. Only the app on
//! Android can do that. `press` and `hold` are only for the stand-in, which has a simulated button. These are only for the app on a phone:
//!
//! | To the app | | Its answer |
//! |---|---|---|
//! | `ask <order>` | Pass this on to `scripts/mac_phone.py`, which has the board | `done`, or `failed <why>` |
//! | `keep 64 <hex>` | Store the keys of this phone, in place of the last ones | `done`, or `failed <why>` |
//! | `kept` | Give them back | `kept 64 <hex>`, or `failed <why>` |
//!
//! **A line that is not exactly like this ends the test.** Nothing is guessed, and nothing is skipped. The number of the
//! bytes shows that some were lost. Changed bytes show in the frames, and after the proof in the seal.

/// The longest line, without its end.
pub const LONGEST: usize = 1100;
/// The most bytes in a frame.
pub const FRAME: usize = 512;

/// What the bridge says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Ready,
    Connected(usize),
    Written,
    Reply(Vec<u8>),
    Disconnected,
    Failed(String),
    Note(String),
    Done,
    Kept(Vec<u8>),
}

/// What the bridge has to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Connect,
    Write(Vec<u8>),
    Disconnect,
    /// Only for the stand-in.
    Press,
    Hold,
    /// Only for the app on Android.
    Forget,
    /// Turns flight mode of an Android phone on or off. The script on the computer does that, and the app does not see it.
    Flight(bool),
    /// Only for the app.
    Ask(String),
    Keep(Vec<u8>),
    Kept,
}

/// Why a line is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    TooLong,
    /// The text ended in the middle of a line.
    Cut,
    /// No such word, or something that does not belong to it.
    Unknown,
}

/// Joins what comes to lines, however it was split.
#[derive(Default)]
pub struct Lines {
    waiting: Vec<u8>,
}

impl Lines {
    pub fn put(&mut self, bytes: &[u8]) {
        self.waiting.extend(bytes);
    }

    /// The next whole line.
    pub fn next_line(&mut self) -> Result<Option<String>, Bad> {
        let end = self.waiting.iter().position(|byte| *byte == b'\n');
        if end.unwrap_or(self.waiting.len()) > LONGEST {
            return Err(Bad::TooLong);
        }
        let Some(end) = end else {
            return Ok(None);
        };
        let line: Vec<u8> = self.waiting.drain(..=end).take(end).collect();
        if !line.iter().all(|byte| (b' '..=b'~').contains(byte)) {
            return Err(Bad::Unknown);
        }
        String::from_utf8(line).map(Some).map_err(|_| Bad::Unknown)
    }

    /// Nothing comes any more.
    pub fn end(&self) -> Result<(), Bad> {
        self.waiting.is_empty().then_some(()).ok_or(Bad::Cut)
    }
}

/// A number as this format writes it, so without a sign and without zeros in front.
fn number(text: &str, most: usize) -> Result<usize, Bad> {
    let number = text.parse::<usize>().map_err(|_| Bad::Unknown)?;
    let is_right = (1..=most).contains(&number) && number.to_string() == text;
    is_right.then_some(number).ok_or(Bad::Unknown)
}

fn bytes(text: &str) -> Result<Vec<u8>, Bad> {
    let (length, hex) = text.split_once(' ').ok_or(Bad::Unknown)?;
    let length = number(length, FRAME)?;
    let digit = |digit: u8| match digit {
        b'0'..=b'9' => Ok(digit - b'0'),
        b'a'..=b'f' => Ok(digit - b'a' + 10),
        _ => Err(Bad::Unknown),
    };
    let (pairs, []) = hex.as_bytes().as_chunks::<2>() else {
        return Err(Bad::Unknown);
    };
    if pairs.len() != length {
        return Err(Bad::Unknown);
    }
    let byte = |[high, low]: &[u8; 2]| Ok(digit(*high)? << 4 | digit(*low)?);
    pairs.iter().map(byte).collect()
}

fn hex(word: &str, bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{word} {} {hex}", bytes.len())
}

/// The word, and what follows it.
fn parts(line: &str) -> (&str, Option<&str>) {
    match line.split_once(' ') {
        Some((word, rest)) => (word, Some(rest)),
        None => (line, None),
    }
}

impl Said {
    pub fn read(line: &str) -> Result<Self, Bad> {
        Ok(match parts(line) {
            ("ready", None) => Self::Ready,
            ("connected", Some(room)) => Self::Connected(number(room, FRAME)?),
            ("written", None) => Self::Written,
            ("reply", Some(frame)) => Self::Reply(bytes(frame)?),
            ("disconnected", None) => Self::Disconnected,
            ("failed", Some(why)) => Self::Failed(why.into()),
            ("note", Some(text)) => Self::Note(text.into()),
            ("done", None) => Self::Done,
            ("kept", Some(keys)) => Self::Kept(bytes(keys)?),
            _ => return Err(Bad::Unknown),
        })
    }

    /// The line, without its end.
    pub fn line(&self) -> String {
        match self {
            Self::Ready => "ready".into(),
            Self::Connected(room) => format!("connected {room}"),
            Self::Written => "written".into(),
            Self::Reply(frame) => hex("reply", frame),
            Self::Disconnected => "disconnected".into(),
            Self::Failed(why) => format!("failed {why}"),
            Self::Note(text) => format!("note {text}"),
            Self::Done => "done".into(),
            Self::Kept(keys) => hex("kept", keys),
        }
    }
}

impl Order {
    pub fn read(line: &str) -> Result<Self, Bad> {
        Ok(match parts(line) {
            ("connect", None) => Self::Connect,
            ("write", Some(frame)) => Self::Write(bytes(frame)?),
            ("disconnect", None) => Self::Disconnect,
            ("press", None) => Self::Press,
            ("hold", None) => Self::Hold,
            ("forget", None) => Self::Forget,
            ("flight", Some("on")) => Self::Flight(true),
            ("flight", Some("off")) => Self::Flight(false),
            ("ask", Some(what)) => Self::Ask(what.into()),
            ("keep", Some(keys)) => Self::Keep(bytes(keys)?),
            ("kept", None) => Self::Kept,
            _ => return Err(Bad::Unknown),
        })
    }

    pub fn line(&self) -> String {
        match self {
            Self::Connect => "connect".into(),
            Self::Write(frame) => hex("write", frame),
            Self::Disconnect => "disconnect".into(),
            Self::Press => "press".into(),
            Self::Hold => "hold".into(),
            Self::Forget => "forget".into(),
            Self::Flight(true) => "flight on".into(),
            Self::Flight(false) => "flight off".into(),
            Self::Ask(what) => format!("ask {what}"),
            Self::Keep(keys) => hex("keep", keys),
            Self::Kept => "kept".into(),
        }
    }
}
