//! What stands in flash. All numbers are little-endian.
//!
//! A bank starts with [`BANK_HEADER`] bytes: a mark that it was erased completely, a word that
//! is cleared before anything else is written, and from byte 16, twice, the part that makes it valid.
//! Records follow, each at a multiple of [`GRAIN`]:
//!
//! | Bytes | Content |
//! |---|---|
//! | 0..4 | All ones. Cleared last, when the rest is known to be right |
//! | 4..8 | CRC-32 of bytes 10 to the end of the value |
//! | 8..10 | Check of bytes 4..8 and 10..16, and of the place of this record |
//! | 10..12 | Owner |
//! | 12..14 | Number of the key |
//! | 14..16 | Length of the value, or `REMOVED` |
//! | 16.. | The value, filled up with ones |

use auris_boot::crc32;

use crate::MAX_VALUE;

/// Records start at multiples of this, and it is the size of a record without its value.
pub const GRAIN: usize = 16;
pub const RECORD_MAX: usize = GRAIN + MAX_VALUE;
/// The part of a record that its CRC covers starts here.
const NAMED_AT: usize = 10;
const REMOVED: u16 = u16::MAX;
pub const DONE: [u8; 4] = [0; 4];

pub const BANK_HEADER: usize = 48;
pub const STARTED_AT: u32 = 4;
pub const VALID_AT: u32 = 16;
pub const ERASED: [u8; 4] = *b"AUER";
const VALID_MAGIC: [u8; 4] = *b"AUST";
const FORMAT: u32 = 1;

/// The bytes that a record takes in flash.
pub const fn size(length: usize) -> usize {
    GRAIN + length.next_multiple_of(GRAIN)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    crc: u32,
    pub owner: u16,
    pub id: u16,
    /// `None` says that the key was removed.
    pub length: Option<u16>,
}

impl Header {
    /// Fills a record for this value, and returns its size.
    pub fn encode(
        owner: u16,
        id: u16,
        value: Option<&[u8]>,
        sequence: u32,
        at: u32,
        to: &mut [u8; RECORD_MAX],
    ) -> usize {
        to.fill(0xFF);
        let bytes = value.unwrap_or(&[]);
        let length = value.map_or(REMOVED, |v| v.len() as u16);
        Self::rename(to, owner, id, length);
        to[GRAIN..][..bytes.len()].copy_from_slice(bytes);
        let crc = crc32(&to[NAMED_AT..GRAIN + bytes.len()]);
        to[4..8].copy_from_slice(&crc.to_le_bytes());
        place(to, sequence, at);
        size(bytes.len())
    }

    /// Writes the key and the length into a record, and nothing else.
    pub fn rename(record: &mut [u8; RECORD_MAX], owner: u16, id: u16, length: u16) {
        record[10..12].copy_from_slice(&owner.to_le_bytes());
        record[12..14].copy_from_slice(&id.to_le_bytes());
        record[14..16].copy_from_slice(&length.to_le_bytes());
    }

    /// `None` if this is not the start of a record that was written to this place.
    pub fn decode(b: &[u8; GRAIN], sequence: u32, at: u32) -> Option<Self> {
        if half(b, 8) != check(b, sequence, at) {
            return None;
        }
        let length = match half(b, 14) {
            REMOVED => None,
            n if usize::from(n) <= MAX_VALUE => Some(n),
            _ => return None,
        };
        Some(Self {
            crc: word(b, 4),
            owner: half(b, 10),
            id: half(b, 12),
            length,
        })
    }

    pub fn size(&self) -> usize {
        size(self.length.unwrap_or(0).into())
    }
}

/// Whether the record was finished. A cut may leave only a part of the word cleared, and a
/// bit may turn with age, so most bits decide. The rest of the record is complete before the
/// first bit of this word changes.
pub fn is_done(record: &[u8]) -> bool {
    word(record, 0).count_zeros() >= 16
}

/// Whether the value of this whole record is the one that was written.
pub fn is_intact(record: &[u8; RECORD_MAX], length: usize) -> bool {
    word(record, 4) == crc32(&record[NAMED_AT..GRAIN + length])
}

/// Prepares a record to be written at this place, as not finished. Its CRC stays, so damage
/// is still seen in a copy.
pub fn place(record: &mut [u8; RECORD_MAX], sequence: u32, at: u32) {
    record[..4].fill(0xFF);
    let check = check(record, sequence, at);
    record[8..10].copy_from_slice(&check.to_le_bytes());
}

/// Depends on the place, so that a value that looks like a record is never taken for one.
fn check(b: &[u8], sequence: u32, at: u32) -> u16 {
    let mut covered = [0; 18];
    covered[..4].copy_from_slice(&b[4..8]);
    covered[4..10].copy_from_slice(&b[NAMED_AT..GRAIN]);
    covered[10..14].copy_from_slice(&sequence.to_le_bytes());
    covered[14..].copy_from_slice(&at.to_le_bytes());
    crc32(&covered) as u16
}

/// The bytes from [`VALID_AT`] that make a bank valid. One of the two copies is enough, because
/// without them all values would be lost.
pub fn valid(sequence: u32) -> [u8; 32] {
    let mut b = [0; 32];
    b[..4].copy_from_slice(&VALID_MAGIC);
    b[4..8].copy_from_slice(&FORMAT.to_le_bytes());
    b[8..12].copy_from_slice(&sequence.to_le_bytes());
    let crc = crc32(&b[..12]);
    b[12..16].copy_from_slice(&crc.to_le_bytes());
    b.copy_within(..16, 16);
    b
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    /// Holds nothing, and its erase ended.
    Clean,
    Valid {
        sequence: u32,
    },
    /// Written by an Auris that keeps its records in another way.
    OtherFormat,
    /// What an erase or a rewrite left when it was cut, or noise.
    Unfinished,
}

impl Bank {
    pub fn decode(b: &[u8; BANK_HEADER]) -> Self {
        if b[..4] == ERASED && b[4..].iter().all(|&b| b == 0xFF) {
            return Bank::Clean;
        }
        b[VALID_AT as usize..]
            .chunks(16)
            .find(|b| b[..4] == VALID_MAGIC && word(b, 12) == crc32(&b[..12]))
            .map_or(Bank::Unfinished, |b| match word(b, 4) {
                FORMAT => Bank::Valid {
                    sequence: word(b, 8),
                },
                _ => Bank::OtherFormat,
            })
    }
}

fn half(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
