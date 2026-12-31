//! Frames on a line that also carries text.
//!
//! A frame starts and ends with a zero byte and has none inside, which COBS takes care of. Text has
//! no zero bytes, so it cannot be part of a frame. Whatever is between two zero bytes counts only
//! if its checksum is right.
//!
//! | Bytes, after COBS is undone | Holds |
//! |---|---|
//! | 0 | Version of this format, 1 |
//! | 1 | Kind of message |
//! | 2 to 3 | Number of the request. The reply has the same |
//! | from 4 | The message |
//! | last 4 | CRC-32 of all bytes before |
//!
//! Numbers have the lowest byte first.

use auris_boot::crc32;

const VERSION: u8 = 1;
const HEAD: usize = 4;
const CRC: usize = 4;

/// The buffer that [`encode`] needs for a message of this many bytes, kind and number not counted.
pub const fn room(message: usize) -> usize {
    let content = HEAD + message + CRC;
    // COBS adds one byte, and one more for each 254. Then a zero at both ends, and one byte to spare
    // for the way that `encode` moves the content.
    content + content / 254 + 1 + 2 + 1
}

/// The message does not fit into the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRoom;

/// Collects the bytes of a message.
pub struct Writer<'a> {
    buffer: &'a mut [u8],
    length: usize,
    full: bool,
}

impl Writer<'_> {
    pub fn put(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        match self.buffer.get_mut(self.length..end) {
            Some(place) => {
                place.copy_from_slice(bytes);
                self.length = end;
            }
            None => self.full = true,
        }
    }
}

/// Makes a whole frame, with its zero bytes. `buffer` has at least [`room`] bytes.
pub fn encode(
    buffer: &mut [u8],
    kind: u8,
    number: u16,
    message: impl FnOnce(&mut Writer),
) -> Result<&[u8], NoRoom> {
    // The content goes in behind, and COBS moves it forward. It never overtakes what it reads.
    let gap = 3 + buffer.len() / 255;
    let mut writer = Writer {
        buffer: buffer.get_mut(gap..).ok_or(NoRoom)?,
        length: 0,
        full: false,
    };
    let [low, high] = number.to_le_bytes();
    writer.put(&[VERSION, kind, low, high]);
    message(&mut writer);
    let crc = crc32(&writer.buffer[..writer.length]);
    writer.put(&crc.to_le_bytes());
    let Writer { length, full, .. } = writer;
    if full {
        return Err(NoRoom);
    }

    buffer[0] = 0;
    // Each block starts with the distance to the next zero, which is left out.
    let (mut block, mut to) = (1, 2);
    for from in gap..gap + length {
        let byte = buffer[from];
        if byte != 0 {
            buffer[to] = byte;
            to += 1;
        }
        if byte == 0 || to - block == 255 {
            buffer[block] = (to - block) as u8;
            block = to;
            to += 1;
        }
    }
    buffer[block] = (to - block) as u8;
    *buffer.get_mut(to).ok_or(NoRoom)? = 0;
    Ok(&buffer[..=to])
}

/// Finds frames in what arrives. Needs no memory beside its `N` bytes, and drops what is longer.
pub struct Receiver<const N: usize> {
    buffer: [u8; N],
    length: usize,
    /// Too much has come since the last zero.
    dropped: bool,
}

/// What a frame held.
pub struct Frame<'a> {
    pub kind: u8,
    pub number: u16,
    pub message: &'a [u8],
}

impl<const N: usize> Default for Receiver<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Receiver<N> {
    pub const fn new() -> Self {
        Self {
            buffer: [0; N],
            length: 0,
            dropped: false,
        }
    }

    /// Takes the next byte. Returns the frame that it ends, if that is whole and undamaged.
    pub fn take(&mut self, byte: u8) -> Option<Frame<'_>> {
        if byte != 0 {
            match self.buffer.get_mut(self.length) {
                Some(place) => {
                    *place = byte;
                    self.length += 1;
                }
                None => self.dropped = true,
            }
            return None;
        }
        let length = core::mem::take(&mut self.length);
        if core::mem::take(&mut self.dropped) {
            return None;
        }
        let length = undo(&mut self.buffer[..length])?;
        let (content, crc) = self.buffer[..length].split_last_chunk::<CRC>()?;
        let (&[version, kind, low, high], message) = content.split_first_chunk::<HEAD>()?;
        let good = u32::from_le_bytes(*crc) == crc32(content) && version == VERSION;
        good.then_some(Frame {
            kind,
            number: u16::from_le_bytes([low, high]),
            message,
        })
    }
}

/// Undoes COBS in place, and returns the new length. The bytes hold no zero.
fn undo(bytes: &mut [u8]) -> Option<usize> {
    let (mut from, mut to) = (0, 0);
    while let Some(&distance) = bytes.get(from) {
        let end = from + usize::from(distance);
        if end > bytes.len() {
            return None;
        }
        bytes.copy_within(from + 1..end, to);
        to += end - from - 1;
        from = end;
        // A block of full length ends without a zero, and so does the last one.
        if distance != 255 && from < bytes.len() {
            bytes[to] = 0;
            to += 1;
        }
    }
    Some(to)
}
