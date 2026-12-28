//! What every message has: a header, and then its fields.

use crate::auris::Role;
use crate::wire::{Decode, Encode, Failed, Reader, Writer, Wrong};

/// The bytes before the fields.
pub const HEADER: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub group: u8,
    /// 1 to 127 from the phone, 128 to 255 from the device.
    pub kind: u8,
    /// The phone chooses it, and the reply repeats it. 0 means that nobody asked.
    pub number: u16,
}

impl Header {
    /// The header of a message, and its fields. `None` if it is too short to have one.
    pub fn split(message: &[u8]) -> Option<(Self, &[u8])> {
        let (&[group, kind, low, high], fields) = message.split_first_chunk::<HEADER>()?;
        let number = u16::from_le_bytes([low, high]);
        let header = Self {
            group,
            kind,
            number,
        };
        Some((header, fields))
    }

    pub(crate) fn write<'b>(
        self,
        fields: &impl Encode,
        out: &'b mut [u8],
    ) -> Result<&'b [u8], Failed> {
        let mut to = Writer::new(out);
        to.put(&[self.group, self.kind]);
        to.put(&self.number);
        to.put(fields);
        to.result()
    }
}

/// A message with its place in the protocol. The generated code implements it.
pub trait Message: Encode {
    const GROUP: u8;
    const KIND: u8;
    /// The largest size, with its header.
    const MOST: usize;
}

/// Writes a message without looking at who gets it, for tests and for programs on a computer. A
/// device uses [`Connection`](crate::Connection). `None` if it has no room or breaks a limit.
pub fn write<'b, M: Message>(number: u16, message: &M, out: &'b mut [u8]) -> Option<&'b [u8]> {
    let header = Header {
        group: M::GROUP,
        kind: M::KIND,
        number,
    };
    header.write(message, out).ok()
}

/// Who may send a request, and what answers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub role: Role,
    /// The scope of the lease that the phone has to hold.
    pub lease: Option<u8>,
    /// The kind of the reply.
    pub reply: u8,
}

/// All requests of one schema.
pub trait Requests<'a>: Sized {
    /// Major and minor.
    const VERSION: [u8; 2];
    /// `None` if there is no such request.
    fn rule(group: u8, kind: u8) -> Option<Rule>;
    fn read(group: u8, kind: u8, from: &mut Reader<'a>) -> Result<Self, Wrong>;
}

/// The fields of a state record. It is sent as [`Changed`].
pub trait Record: Encode {
    const ID: u8;
    /// The largest size of its fields.
    const MOST: usize;
}

/// A state record, with the number of its last change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed<T> {
    pub revision: u32,
    pub record: T,
}

impl<T: Record> Message for Changed<T> {
    const GROUP: u8 = 0x41;
    const KIND: u8 = 128 + T::ID;
    const MOST: usize = HEADER + 4 + T::MOST;
}

impl<T: Encode> Encode for Changed<T> {
    fn encode(&self, to: &mut Writer<'_>) {
        to.put(&self.revision);
        to.put(&self.record);
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Changed<T> {
    fn decode(from: &mut Reader<'a>) -> Result<Self, Wrong> {
        Ok(Self {
            revision: from.value()?,
            record: from.value()?,
        })
    }
}

/// The fields of a telemetry message. It is sent as [`Reading`].
pub trait Telemetry: Encode {
    const ID: u8;
    /// The largest size of its fields.
    const MOST: usize;
}

/// One reading, with its place in the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading<T> {
    /// Rises with each reading, also with one that was dropped, and wraps.
    pub count: u16,
    /// Milliseconds since the start. It wraps.
    pub at_ms: u32,
    pub values: T,
}

impl<T: Telemetry> Message for Reading<T> {
    const GROUP: u8 = 0x42;
    const KIND: u8 = 128 + T::ID;
    const MOST: usize = HEADER + 6 + T::MOST;
}

impl<T: Encode> Encode for Reading<T> {
    fn encode(&self, to: &mut Writer<'_>) {
        to.put(&self.count);
        to.put(&self.at_ms);
        to.put(&self.values);
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Reading<T> {
    fn decode(from: &mut Reader<'a>) -> Result<Self, Wrong> {
        Ok(Self {
            count: from.value()?,
            at_ms: from.value()?,
            values: from.value()?,
        })
    }
}
