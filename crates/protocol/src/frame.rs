//! Messages in pieces. One Bluetooth write or notification holds one frame.
//!
//! The first frame is `80`, or `C0` if the message is sealed, the length of the message in 2 bytes, and its start. Each next one is
//! its index, `01` to `3F`, and more bytes.

use zeroize::Zeroize;

use crate::auris::Reason;
use crate::connection::Answer;
use crate::limits::FRAME_MS;
use crate::message::{HEADER, Header};

/// A longer one would need two packets on the air.
pub const MAX_FRAME: usize = 244;
/// What Bluetooth has room for without agreeing on more.
const LEAST_ROOM: usize = 20;
const FIRST: u8 = 0x80;
const FIRST_SEALED: u8 = 0xC0;
const LAST_INDEX: u8 = 0x3F;

/// Cuts one message into frames.
pub struct Frames<'a> {
    rest: &'a [u8],
    first: u8,
    length: [u8; 2],
    index: u8,
    room: usize,
}

impl<'a> Frames<'a> {
    /// `room` is what one write or notification holds, which is the ATT MTU less 3. `None` if that is
    /// less than Bluetooth allows, or the message is empty or does not fit into 64 frames.
    pub fn new(message: &'a [u8], room: usize) -> Option<Self> {
        let room = room.min(MAX_FRAME);
        if room < LEAST_ROOM || message.is_empty() {
            return None;
        }
        let most = room - 3 + usize::from(LAST_INDEX) * (room - 1);
        let length = u16::try_from(message.len()).ok()?;
        (message.len() <= most).then_some(Self {
            rest: message,
            first: FIRST,
            length: length.to_le_bytes(),
            index: 0,
            room,
        })
    }

    /// The same for a message that is sealed. The frames say so.
    pub fn sealed(message: &'a [u8], room: usize) -> Option<Self> {
        let frames = Self::new(message, room)?;
        Some(Self {
            first: FIRST_SEALED,
            ..frames
        })
    }

    /// The next frame, or `None` after the last one.
    pub fn next<'b>(&mut self, out: &'b mut [u8; MAX_FRAME]) -> Option<&'b [u8]> {
        if self.rest.is_empty() {
            return None;
        }
        let start = if self.index == 0 {
            out[..3].copy_from_slice(&[self.first, self.length[0], self.length[1]]);
            3
        } else {
            out[0] = self.index;
            1
        };
        self.index += 1;
        let (part, rest) = self.rest.split_at(self.rest.len().min(self.room - start));
        out[start..][..part.len()].copy_from_slice(part);
        self.rest = rest;
        Some(&out[..start + part.len()])
    }
}

/// A frame that is refused, and the request that it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub reason: Reason,
    /// 0 if it is not known, like the number.
    pub group: u8,
    pub number: u16,
}

impl Refusal {
    /// The message to send back.
    pub fn answer(&self) -> Answer {
        Answer::refused(self.group, self.number, self.reason.into(), 0)
    }
}

impl From<Reason> for Refusal {
    fn from(reason: Reason) -> Self {
        Self {
            reason,
            group: 0,
            number: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Between two messages.
    Idle,
    /// In a message. The index of the next frame, and when the last one came.
    Within { next: u8, last_ms: u32 },
    /// After a refused frame. The frames that still belong to it are ignored.
    Skipping,
}

/// Puts frames together, up to messages of `N` bytes.
pub struct Joiner<const N: usize> {
    buffer: [u8; N],
    length: usize,
    filled: usize,
    state: State,
    /// The first byte of a message that it takes.
    first: u8,
}

impl<const N: usize> Default for Joiner<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Joiner<N> {
    pub const fn new() -> Self {
        Self {
            buffer: [0; N],
            length: 0,
            filled: 0,
            state: State::Idle,
            first: FIRST,
        }
    }

    /// From now on it takes only sealed messages, and before this it takes none. Forgets what it has of a message
    /// that is not sealed. After a refusal from here on, the connection has to end, because a sealed message is lost.
    pub fn only_sealed(&mut self) {
        self.clear();
        self.first = FIRST_SEALED;
    }

    /// Forgets the message, and overwrites it.
    pub fn clear(&mut self) {
        self.buffer.zeroize();
        self.length = 0;
        self.filled = 0;
        self.state = State::Idle;
    }

    /// Takes one frame, and gives the message if it was the last one of it. `now_ms` is any clock
    /// that wraps at 32 bits. After a refusal, everything up to the next first frame is lost.
    pub fn put(&mut self, frame: &[u8], now_ms: u32) -> Result<Option<&[u8]>, Refusal> {
        let before = core::mem::replace(&mut self.state, State::Skipping);
        let (part, next) = match *frame {
            [first, low, high, ref part @ ..] if first == self.first => {
                self.length = u16::from_le_bytes([low, high]).into();
                self.filled = 0;
                if self.length > N {
                    let header = Header::split(part).map(|(header, _)| header);
                    return Err(Refusal {
                        reason: Reason::TooLarge,
                        group: header.map_or(0, |h| h.group),
                        number: header.map_or(0, |h| h.number),
                    });
                }
                if self.length < HEADER {
                    return Err(Reason::Malformed.into());
                }
                (part, 1)
            }
            [index @ 1..=LAST_INDEX, ref part @ ..] => match before {
                State::Skipping => return Ok(None),
                State::Within { next, last_ms }
                    if next == index && now_ms.wrapping_sub(last_ms) <= FRAME_MS =>
                {
                    (part, index + 1)
                }
                _ => return Err(Reason::Malformed.into()),
            },
            // Also a sealed message before the proof, and one that is not sealed after it.
            _ => return Err(Reason::Malformed.into()),
        };
        let room = self.buffer[..self.length].get_mut(self.filled..self.filled + part.len());
        match room {
            Some(room) if !part.is_empty() => room.copy_from_slice(part),
            _ => return Err(Reason::Malformed.into()),
        }
        self.filled += part.len();
        if self.filled < self.length {
            self.state = State::Within {
                next,
                last_ms: now_ms,
            };
            return Ok(None);
        }
        self.state = State::Idle;
        Ok(self.message())
    }

    /// The message that [`put`](Self::put) has given last, until the next frame comes.
    pub fn message(&self) -> Option<&[u8]> {
        let whole = self.state == State::Idle && self.filled > 0;
        whole.then(|| &self.buffer[..self.length])
    }

    /// The same, to open it in its place.
    pub fn message_mut(&mut self) -> Option<&mut [u8]> {
        let whole = self.state == State::Idle && self.filled > 0;
        whole.then(|| &mut self.buffer[..self.length])
    }
}
