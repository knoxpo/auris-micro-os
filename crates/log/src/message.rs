//! What goes over the line, in the frames of `auris-link`.
//!
//! [`MESSAGES`] holds one or more messages, one behind the other:
//!
//! | Bytes | Hold |
//! |---|---|
//! | 1 | How many bytes follow |
//! | 2 | The lowest bytes of the running number. A message that was dropped has one too |
//! | 2 | The number of the text, which is its place in the part `.auris_log` of the program file |
//! | 6 | Microseconds since the start |
//! | the rest | The values |
//!
//! [`STATE`] says which program this is:
//!
//! | Bytes | Hold |
//! |---|---|
//! | 8 | The build ID, or zeros if the device cannot read it |
//! | 4 | The running number of the next message that goes out. All before it were sent or dropped |
//! | 1 | 1 for the first one after the start, otherwise 0 |
//!
//! Numbers have the lowest byte first.

/// The kinds of the frames. Updates and the shell use others.
pub const STATE: u8 = 176;
pub const MESSAGES: u8 = 177;

/// The bytes of a message before its values.
pub const HEAD: usize = 11;
/// The most bytes of messages in one frame. With them, the frame has 126 bytes, which is what the send
/// buffer of the ESP32 takes at once.
pub const PAYLOAD: usize = 115;
const _: () = assert!(HEAD + crate::ROOM <= PAYLOAD);

/// Everything before the values.
#[inline(always)]
pub(crate) fn head(number: u16, text: u16, time: u64, values: usize) -> [u8; HEAD] {
    let ([n0, n1], [t0, t1]) = (number.to_le_bytes(), text.to_le_bytes());
    let [a, b, c, d, e, f, ..] = time.to_le_bytes();
    let length = (HEAD - 1 + values) as u8;
    [length, n0, n1, t0, t1, a, b, c, d, e, f]
}

/// A message that has arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message<'a> {
    pub number: u16,
    pub text: u16,
    /// Microseconds since the start.
    pub time: u64,
    /// For [`read_values`](crate::read_values).
    pub values: &'a [u8],
}

/// Takes the messages of a frame apart. `None` if it holds anything else.
pub fn read(mut rest: &[u8]) -> Option<impl Iterator<Item = Message<'_>>> {
    let start = rest;
    while !rest.is_empty() {
        (_, rest) = read_one(rest)?;
    }
    rest = start;
    Some(core::iter::from_fn(move || {
        let (message, after) = read_one(rest)?;
        rest = after;
        Some(message)
    }))
}

fn read_one(bytes: &[u8]) -> Option<(Message<'_>, &[u8])> {
    let (&length, after) = bytes.split_first()?;
    let (message, rest) = after.split_at_checked(length.into())?;
    let (&[n0, n1, t0, t1, a, b, c, d, e, f], values) = message.split_first_chunk()?;
    let message = Message {
        number: u16::from_le_bytes([n0, n1]),
        text: u16::from_le_bytes([t0, t1]),
        time: u64::from_le_bytes([a, b, c, d, e, f, 0, 0]),
        values,
    };
    Some((message, rest))
}

/// What a frame of the kind [`STATE`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub build: [u8; 8],
    pub next: u32,
    pub first: bool,
}

impl State {
    pub fn to_bytes(self) -> [u8; 13] {
        let mut bytes = [0; 13];
        bytes[..8].copy_from_slice(&self.build);
        bytes[8..12].copy_from_slice(&self.next.to_le_bytes());
        bytes[12] = self.first.into();
        bytes
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (build, rest) = bytes.split_first_chunk()?;
        let &[a, b, c, d, first @ 0..=1] = rest else {
            return None;
        };
        Some(Self {
            build: *build,
            next: u32::from_le_bytes([a, b, c, d]),
            first: first == 1,
        })
    }
}
