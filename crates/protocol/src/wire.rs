//! Values as bytes: the lowest byte first, without padding, and one way to write each value.

/// Why bytes are no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// A wrong length, or bytes that the type does not have.
    Malformed,
    /// A value outside of its limits, or one that an enum does not have.
    OutOfRange,
}

pub trait Encode {
    fn encode(&self, to: &mut Writer<'_>);
}

pub trait Decode<'a>: Sized {
    fn decode(from: &mut Reader<'a>) -> Result<Self, Wrong>;
}

pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn value<T: Decode<'a>>(&mut self) -> Result<T, Wrong> {
        T::decode(self)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Wrong> {
        let (taken, rest) = self.0.split_first_chunk().ok_or(Wrong::Malformed)?;
        self.0 = rest;
        Ok(*taken)
    }

    fn bytes(&mut self, length: usize) -> Result<&'a [u8], Wrong> {
        let (taken, rest) = self.0.split_at_checked(length).ok_or(Wrong::Malformed)?;
        self.0 = rest;
        Ok(taken)
    }
}

/// Writes into a buffer. What does not fit, or breaks a limit, is noticed by [`finish`](Self::finish).
pub struct Writer<'b> {
    out: &'b mut [u8],
    length: usize,
    failed: Option<Failed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failed {
    NoRoom,
    Limit,
}

impl<'b> Writer<'b> {
    pub fn new(out: &'b mut [u8]) -> Self {
        Self {
            out,
            length: 0,
            failed: None,
        }
    }

    pub fn put(&mut self, value: &(impl Encode + ?Sized)) {
        value.encode(self);
    }

    /// The message is not written if one of its values breaks a limit of the schema.
    pub fn limit(&mut self, kept: bool) {
        if !kept {
            self.failed = Some(Failed::Limit);
        }
    }

    fn bytes(&mut self, bytes: &[u8]) {
        let room = self.out.get_mut(self.length..);
        match room.and_then(|room| room.get_mut(..bytes.len())) {
            Some(room) => {
                room.copy_from_slice(bytes);
                self.length += bytes.len();
            }
            None => self.failed = self.failed.or(Some(Failed::NoRoom)),
        }
    }

    pub(crate) fn result(self) -> Result<&'b [u8], Failed> {
        match self.failed {
            None => Ok(&self.out[..self.length]),
            Some(failed) => Err(failed),
        }
    }

    /// What was written, or `None` if it had no room or broke a limit.
    pub fn finish(self) -> Option<&'b [u8]> {
        self.result().ok()
    }
}

/// Fields that are bytes already, without a length.
pub(crate) struct Raw<'a>(pub &'a [u8]);

impl Encode for Raw<'_> {
    fn encode(&self, to: &mut Writer<'_>) {
        to.bytes(self.0);
    }
}

impl<A: Encode, B: Encode> Encode for (A, B) {
    fn encode(&self, to: &mut Writer<'_>) {
        to.put(&self.0);
        to.put(&self.1);
    }
}

macro_rules! numbers {
    ($($number:ty),*) => {$(
        impl Encode for $number {
            fn encode(&self, to: &mut Writer<'_>) {
                to.bytes(&self.to_le_bytes());
            }
        }

        impl Decode<'_> for $number {
            fn decode(from: &mut Reader<'_>) -> Result<Self, Wrong> {
                from.array().map(Self::from_le_bytes)
            }
        }
    )*};
}
numbers!(u8, u16, u32, i8, i16, i32);

impl Encode for bool {
    fn encode(&self, to: &mut Writer<'_>) {
        to.bytes(&[u8::from(*self)]);
    }
}

impl Decode<'_> for bool {
    fn decode(from: &mut Reader<'_>) -> Result<Self, Wrong> {
        match from.array()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(Wrong::Malformed),
        }
    }
}

impl Encode for &str {
    fn encode(&self, to: &mut Writer<'_>) {
        match u8::try_from(self.len()) {
            Ok(length) => {
                to.bytes(&[length]);
                to.bytes(self.as_bytes());
            }
            Err(_) => to.limit(false),
        }
    }
}

impl<'a> Decode<'a> for &'a str {
    fn decode(from: &mut Reader<'a>) -> Result<Self, Wrong> {
        let [length] = from.array()?;
        str::from_utf8(from.bytes(length.into())?).map_err(|_| Wrong::Malformed)
    }
}

impl Encode for &[u8] {
    fn encode(&self, to: &mut Writer<'_>) {
        match u16::try_from(self.len()) {
            Ok(length) => {
                to.put(&length);
                to.bytes(self);
            }
            Err(_) => to.limit(false),
        }
    }
}

impl<'a> Decode<'a> for &'a [u8] {
    fn decode(from: &mut Reader<'a>) -> Result<Self, Wrong> {
        let length: u16 = from.value()?;
        from.bytes(length.into())
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    fn encode(&self, to: &mut Writer<'_>) {
        for value in self {
            to.put(value);
        }
    }
}

impl<'a, T: Decode<'a> + Copy, const N: usize> Decode<'a> for [T; N] {
    fn decode(from: &mut Reader<'a>) -> Result<Self, Wrong> {
        const { assert!(N > 0, "a list in a message has at least one value") };
        let mut values = [from.value()?; N];
        for value in values.iter_mut().skip(1) {
            *value = from.value()?;
        }
        Ok(values)
    }
}
