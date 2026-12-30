//! The two frames of the clock on the cable, beside those of the shell and of updates.
//!
//! Numbers have the lowest byte first. A message with any other length is no message.
//!
//! | Kind | From | Holds |
//! |---|---|---|
//! | 48 | The computer | Its time, 8 bytes, in milliseconds since 1970 |
//! | 176 | The device | [`What`], 1 byte. Its time before, 8 bytes, or 0. Its time now, 8 bytes, or 0. How far off that can be, 4 bytes, in milliseconds |
//!
//! The device sends the second one as an answer, and once by itself when it begins to listen, with the number
//! 0. So a computer that only listens knows that the time is wanted, and sends nothing to a program that
//! does not know what to do with it.
//!
//! The shell of a release takes no such frame. Its command `time` prints an [`Answer`] as text.

use core::fmt;

use auris_link::{Frame, NoRoom, encode, room};

use crate::Utc;

pub const REQUEST: u8 = 48;
pub const ANSWER: u8 = 176;
const REQUEST_LEN: usize = 8;
const ANSWER_LEN: usize = 21;
/// The longest frame of the device.
pub const MAX_ANSWER: usize = room(ANSWER_LEN);

/// Why a device refuses a time.
pub const REFUSED: &str = "the clock takes no time before 2026 or after 2099";

/// What the device did with the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum What {
    /// Nothing yet: it listens now, and wants the time.
    Wants = 0,
    /// It had none.
    First = 1,
    /// It was a little off.
    Corrected = 2,
    /// Its own time is as good, so it stays.
    Kept = 3,
    /// It was off by more than 2 seconds.
    Jumped = 4,
    /// It does not take this time, which is before 2026 or after 2099.
    Refused = 5,
}

impl What {
    const ALL: [Self; 6] = [
        Self::Wants,
        Self::First,
        Self::Corrected,
        Self::Kept,
        Self::Jumped,
        Self::Refused,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Wants => "wants",
            Self::First => "first",
            Self::Corrected => "corrected",
            Self::Kept => "kept",
            Self::Jumped => "jumped",
            Self::Refused => "refused",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    pub what: What,
    pub before: Option<Utc>,
    pub now: Option<Utc>,
    pub within_ms: u32,
}

/// The frame of the computer. `buffer` has at least [`MAX_ANSWER`] bytes.
pub fn request(buffer: &mut [u8], number: u16, now: Utc) -> Result<&[u8], NoRoom> {
    encode(buffer, REQUEST, number, |to| {
        to.put(&now.as_millis().to_le_bytes());
    })
}

/// The time in a frame of the computer, if it is one of the clock.
pub fn requested(frame: &Frame) -> Option<Utc> {
    let time = <[u8; REQUEST_LEN]>::try_from(frame.message).ok()?;
    (frame.kind == REQUEST).then(|| Utc::from_millis(u64::from_le_bytes(time)))
}

impl Answer {
    /// `buffer` has at least [`MAX_ANSWER`] bytes.
    pub fn frame<'a>(&self, buffer: &'a mut [u8], number: u16) -> Result<&'a [u8], NoRoom> {
        let time = |utc: Option<Utc>| utc.map_or(0, Utc::as_millis).to_le_bytes();
        encode(buffer, ANSWER, number, |to| {
            to.put(&[self.what as u8]);
            to.put(&time(self.before));
            to.put(&time(self.now));
            to.put(&self.within_ms.to_le_bytes());
        })
    }

    pub fn read(frame: &Frame) -> Option<Self> {
        let bytes = <&[u8; ANSWER_LEN]>::try_from(frame.message).ok()?;
        let time = |at: usize| {
            let millis = u64::from_le_bytes(core::array::from_fn(|i| bytes[at + i]));
            (millis != 0).then(|| Utc::from_millis(millis))
        };
        let what = *What::ALL.get(usize::from(bytes[0]))?;
        (frame.kind == ANSWER).then(|| Self {
            what,
            before: time(1),
            now: time(9),
            within_ms: u32::from_le_bytes(core::array::from_fn(|i| bytes[17 + i])),
        })
    }

    /// Reads what [`Display`](fmt::Display) has written, with nothing before or behind it.
    pub fn parse(text: &str) -> Option<Self> {
        let (what, rest) = text.split_once(": from ")?;
        let (before, rest) = rest.split_once(" to ")?;
        let (now, rest) = rest.split_once(", within ")?;
        let time = |text: &str| {
            let millis = text.parse().ok()?;
            Some((millis != 0).then(|| Utc::from_millis(millis)))
        };
        Some(Self {
            what: What::ALL.into_iter().find(|w| w.name() == what)?,
            before: time(before)?,
            now: time(now)?,
            within_ms: rest.strip_suffix(" ms")?.parse().ok()?,
        })
    }
}

/// Such as `jumped: from 1767225600000 to 1767229200000, within 1480 ms`. A time that is not known is 0.
impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [before, now] = [self.before, self.now].map(|utc| utc.map_or(0, Utc::as_millis));
        let (what, within) = (self.what.name(), self.within_ms);
        write!(f, "{what}: from {before} to {now}, within {within} ms")
    }
}
