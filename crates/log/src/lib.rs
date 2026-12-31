//! The compact log: a program sends the number of a text and the values, and the computer has the texts.
//!
//! This package knows no chip. It turns [`Value`]s into bytes, keeps messages in a [`Buffer`] until a
//! thread sends them, and reads them again on the computer. How a message looks is described in
//! [`message`].
#![no_std]
#![forbid(unsafe_code)]

mod buffer;
mod frame;
pub mod message;
mod value;

pub use buffer::{Buffer, Found};
pub use frame::{Frame, next_frame};
pub use value::{Decimal, Loggable, MAX_VALUES, ROOM, Read, Value, Values, Whole, read_values};

/// How important a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Something does not work.
    Error = 1,
    /// Something may stop working.
    Warn = 2,
    /// What the program does.
    Info = 3,
    /// Details for whoever looks for a mistake.
    Debug = 4,
}

/// In the image of a program with a thread that sends its messages. `auris build` looks for it, and warns if
/// there are messages and no such thread.
///
/// Behind it are [`TEXTS_ID`] bytes, which are zeros in the compiled program. Whoever makes the image puts the
/// start of the hash of all texts there. So the image, and with it the build ID, is another one if only a
/// text has changed.
pub const MARK: [u8; 12] = *b"\x01AurisLogs\x01\0";
/// See [`MARK`].
pub const TEXTS_ID: usize = 8;
