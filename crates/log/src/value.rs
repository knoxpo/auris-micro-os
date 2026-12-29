//! The values of a message, as bytes and back.
//!
//! | First byte | What follows |
//! |---|---|
//! | `0x00` to `0x08` | A whole number without a sign, in so many bytes |
//! | `0x10` to `0x18` | One with a sign, in so many bytes |
//! | `0x20`, `0x21` | Nothing. False and true |
//! | `0x30` | An `f32`, 4 bytes |
//! | `0x40`, `0x41` | The length of a text in one byte, then the text. With `0x41`, the end was cut off |
//!
//! The lowest byte comes first. Bytes at the top that say nothing are left out, so a small number is short.

/// The most values in one message.
pub const MAX_VALUES: usize = 6;
/// The most bytes that the values of one message take.
pub const ROOM: usize = 64;
/// The most bytes that a number takes, with its first one.
const NUMBER: usize = 9;
// All numbers fit, and each text gets some of the room.
const _: () = assert!(MAX_VALUES * NUMBER + 8 < ROOM);

const UNSIGNED: u8 = 0x00;
const SIGNED: u8 = 0x10;
const BOOL: u8 = 0x20;
const FLOAT: u8 = 0x30;
const TEXT: u8 = 0x40;
const CUT_TEXT: u8 = 0x41;

/// One value of a message.
#[derive(Clone, Copy, Debug)]
pub enum Value {
    Unsigned(u64),
    Signed(i64),
    Bool(bool),
    /// The bits of an `f32`.
    Float(u32),
    Text(&'static str),
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a value of a log message",
    label = "not for the log",
    note = "a log message takes whole numbers up to 64 bits, `bool`, `f32` and `&'static str`. Keys and user data do not belong in it"
)]
/// What can be a value of a log message.
///
/// There is no array, no slice and no text that is made while the program runs. So a key or something that
/// a person has typed does not get into the log by mistake.
pub trait Loggable {
    #[doc(hidden)]
    fn value(&self) -> Value;
}

macro_rules! numbers {
    ($kind:ident $to:ty: $($from:ty)*) => {$(
        impl Loggable for $from {
            #[inline(always)]
            fn value(&self) -> Value {
                Value::$kind(*self as $to)
            }
        }
        impl Whole for $from {}
    )*};
}
numbers!(Unsigned u64: u8 u16 u32 u64 usize);
numbers!(Signed i64: i8 i16 i32 i64 isize);

impl Loggable for bool {
    #[inline(always)]
    fn value(&self) -> Value {
        Value::Bool(*self)
    }
}

impl Loggable for f32 {
    #[inline(always)]
    fn value(&self) -> Value {
        Value::Float(self.to_bits())
    }
}

impl Loggable for &'static str {
    #[inline(always)]
    fn value(&self) -> Value {
        Value::Text(self)
    }
}

/// What `{:x}` and `{:#x}` can show.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be shown with `{{:x}}`",
    label = "no whole number",
    note = "in a log message, `{{:x}}` and `{{:#x}}` are for whole numbers up to 64 bits"
)]
pub trait Whole: Loggable {
    #[doc(hidden)]
    #[inline(always)]
    fn whole(&self) -> Value {
        self.value()
    }
}

/// What `{:.2}` can show.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be shown with a number of digits",
    label = "no `f32`",
    note = "in a log message, `{{:.2}}` is for an `f32`"
)]
pub trait Decimal: Loggable {
    #[doc(hidden)]
    #[inline(always)]
    fn decimal(&self) -> Value {
        self.value()
    }
}
impl Decimal for f32 {}

/// The values of one message as bytes.
pub struct Values {
    bytes: [u8; ROOM],
    length: usize,
}

impl Values {
    /// Takes at most [`MAX_VALUES`]. The macros refuse more. Only a text can be cut.
    pub fn new(values: &[Value]) -> Self {
        let mut to = Self {
            bytes: [0; ROOM],
            length: 0,
        };
        let values = &values[..values.len().min(MAX_VALUES)];
        for (i, value) in values.iter().enumerate() {
            match *value {
                Value::Unsigned(number) => {
                    let used = (64 - number.leading_zeros()).div_ceil(8);
                    to.number(UNSIGNED, number.to_le_bytes(), used as usize);
                }
                Value::Signed(number) => {
                    // One bit more, for the sign. Only 0 needs none.
                    let same = number.leading_zeros().max(number.leading_ones());
                    let used = if number == 0 {
                        0
                    } else {
                        (65 - same).div_ceil(8)
                    };
                    to.number(SIGNED, number.to_le_bytes(), used as usize);
                }
                Value::Bool(yes) => to.put(&[BOOL | u8::from(yes)]),
                Value::Float(bits) => {
                    to.put(&[FLOAT]);
                    to.put(&bits.to_le_bytes());
                }
                Value::Text(text) => {
                    // Everything behind it still has to fit.
                    let after = (values.len() - i - 1) * NUMBER;
                    let end = text.floor_char_boundary(ROOM - to.length - after - 2);
                    let first = if end == text.len() { TEXT } else { CUT_TEXT };
                    to.put(&[first, end as u8]);
                    to.put(&text.as_bytes()[..end]);
                }
            }
        }
        to
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    fn number(&mut self, kind: u8, bytes: [u8; 8], used: usize) {
        self.put(&[kind | used as u8]);
        self.put(&bytes[..used]);
    }

    fn put(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        if let Some(place) = self.bytes.get_mut(self.length..end) {
            place.copy_from_slice(bytes);
            self.length = end;
        }
    }
}

/// A value that has arrived.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Read<'a> {
    Unsigned(u64),
    Signed(i64),
    Bool(bool),
    Float(f32),
    Text {
        text: &'a str,
        /// Its end is missing, because it was too long.
        cut: bool,
    },
}

/// Reads the values of a message. The last one is `Err` if the rest is not what a program sends.
pub fn read_values(bytes: &[u8]) -> impl Iterator<Item = Result<Read<'_>, ()>> {
    let mut rest = bytes;
    core::iter::from_fn(move || {
        let (&first, after) = rest.split_first()?;
        let read = read_value(first, after);
        rest = read.map_or(&[], |(_, rest)| rest);
        Some(read.map(|(value, _)| value).ok_or(()))
    })
}

fn read_value(first: u8, after: &[u8]) -> Option<(Read<'_>, &[u8])> {
    let used = usize::from(first & 0xF);
    match first {
        BOOL | 0x21 => return Some((Read::Bool(first != BOOL), after)),
        FLOAT => {
            let (bytes, rest) = after.split_first_chunk()?;
            return Some((Read::Float(f32::from_le_bytes(*bytes)), rest));
        }
        TEXT | CUT_TEXT => {
            let (&length, after) = after.split_first()?;
            let (text, rest) = after.split_at_checked(length.into())?;
            let text = core::str::from_utf8(text).ok()?;
            let cut = first == CUT_TEXT;
            return Some((Read::Text { text, cut }, rest));
        }
        _ if used > 8 => return None,
        _ => {}
    }
    let (bytes, rest) = after.split_at_checked(used)?;
    let is_negative = bytes.last().is_some_and(|top| top & 0x80 != 0);
    let value = match first & 0xF0 {
        UNSIGNED => {
            let mut whole = [0; 8];
            whole[..used].copy_from_slice(bytes);
            Read::Unsigned(u64::from_le_bytes(whole))
        }
        SIGNED => {
            let mut whole = [if is_negative { 0xFF } else { 0 }; 8];
            whole[..used].copy_from_slice(bytes);
            Read::Signed(i64::from_le_bytes(whole))
        }
        _ => return None,
    };
    Some((value, rest))
}
