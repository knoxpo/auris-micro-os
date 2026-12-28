//! The two records as bytes in flash. All numbers are little-endian.

use crate::Slot;

pub const IMAGE_RECORD_LEN: usize = 60;
pub const SELECTION_RECORD_LEN: usize = 32;

const IMAGE_MAGIC: u32 = u32::from_le_bytes(*b"AUIM");
const SELECTION_MAGIC: u32 = u32::from_le_bytes(*b"AUSE");
const FORMAT: u32 = 1;

pub(crate) const TRIED_AT: u32 = 20;
pub(crate) const CONFIRMED_AT: u32 = 24;
pub(crate) const REJECTED_AT: u32 = 28;
/// A state word that is set. Erased flash reads as all ones, which is "not set".
pub(crate) const SET: [u8; 4] = [0; 4];

const BOOTLOADER_MAGIC: u32 = u32::from_le_bytes(*b"AUBL");
pub const BOOTLOADER_MARK_LEN: usize = 12;

/// What a bootloader holds to say its number. The port chooses a fixed place for it.
pub const fn bootloader_mark(number: u32) -> [u32; BOOTLOADER_MARK_LEN / 4] {
    [BOOTLOADER_MAGIC.to_le(), number.to_le(), (!number).to_le()]
}

/// The number in a mark. A bootloader from before there were numbers has no mark, and counts as 0.
pub fn bootloader_number(mark: &[u8; BOOTLOADER_MARK_LEN]) -> u32 {
    let number = word(mark, 4);
    if word(mark, 0) == BOOTLOADER_MAGIC && word(mark, 8) == !number {
        number
    } else {
        0
    }
}

/// Describes the program in a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageRecord {
    pub target: u32,
    /// Bytes from the start of the slot. A multiple of 4.
    pub length: u32,
    /// Major, minor and patch.
    pub version: [u16; 3],
    pub sha256: [u8; 32],
}

impl ImageRecord {
    /// Where the hash is in the record.
    pub const SHA256_AT: u32 = 24;

    pub fn to_bytes(&self) -> [u8; IMAGE_RECORD_LEN] {
        let mut b = [0; IMAGE_RECORD_LEN];
        b[0..4].copy_from_slice(&IMAGE_MAGIC.to_le_bytes());
        b[4..8].copy_from_slice(&FORMAT.to_le_bytes());
        b[8..12].copy_from_slice(&self.target.to_le_bytes());
        b[12..16].copy_from_slice(&self.length.to_le_bytes());
        for (i, part) in self.version.iter().enumerate() {
            b[16 + i * 2..18 + i * 2].copy_from_slice(&part.to_le_bytes());
        }
        // 22..24 is reserved and stays zero.
        b[Self::SHA256_AT as usize..56].copy_from_slice(&self.sha256);
        let crc = crc32(&b[..56]);
        b[56..60].copy_from_slice(&crc.to_le_bytes());
        b
    }

    pub fn from_bytes(b: &[u8; IMAGE_RECORD_LEN]) -> Option<Self> {
        if word(b, 0) != IMAGE_MAGIC || word(b, 4) != FORMAT || word(b, 56) != crc32(&b[..56]) {
            return None;
        }
        let part = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
        let mut sha256 = [0; 32];
        sha256.copy_from_slice(&b[Self::SHA256_AT as usize..56]);
        Some(Self {
            target: word(b, 8),
            length: word(b, 12),
            version: [part(16), part(18), part(20)],
            sha256,
        })
    }
}

/// One selection of a slot, and how far its trial got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub sequence: u32,
    pub slot: Slot,
    pub tried: bool,
    pub confirmed: bool,
    pub rejected: bool,
}

impl Selection {
    pub fn new(sequence: u32, slot: Slot) -> Self {
        Self {
            sequence,
            slot,
            tried: false,
            confirmed: false,
            rejected: false,
        }
    }

    pub fn to_bytes(&self) -> [u8; SELECTION_RECORD_LEN] {
        let mut b = [0xFF; SELECTION_RECORD_LEN];
        b[0..4].copy_from_slice(&SELECTION_MAGIC.to_le_bytes());
        b[4..8].copy_from_slice(&FORMAT.to_le_bytes());
        b[8..12].copy_from_slice(&self.sequence.to_le_bytes());
        b[12..16].copy_from_slice(&(self.slot as u32).to_le_bytes());
        // The check covers what never changes, not the state words after it.
        let crc = crc32(&b[..16]);
        b[16..20].copy_from_slice(&crc.to_le_bytes());
        for (at, set) in [
            (TRIED_AT, self.tried),
            (CONFIRMED_AT, self.confirmed),
            (REJECTED_AT, self.rejected),
        ] {
            if set {
                b[at as usize..at as usize + 4].copy_from_slice(&SET);
            }
        }
        b
    }

    pub fn from_bytes(b: &[u8; SELECTION_RECORD_LEN]) -> Option<Self> {
        if word(b, 0) != SELECTION_MAGIC || word(b, 4) != FORMAT || word(b, 16) != crc32(&b[..16]) {
            return None;
        }
        let slot = match word(b, 12) {
            0 => Slot::A,
            1 => Slot::B,
            _ => return None,
        };
        Some(Self {
            sequence: word(b, 8),
            slot,
            // A write that a power cut stopped halfway leaves some ones. Only a complete
            // write counts as tried or confirmed, but any trace of a refusal does.
            tried: word(b, TRIED_AT as usize) == 0,
            confirmed: word(b, CONFIRMED_AT as usize) == 0,
            rejected: word(b, REJECTED_AT as usize) != u32::MAX,
        })
    }

    /// Compares sequence numbers so that the counter may wrap.
    pub fn is_newer_than(&self, other: &Self) -> bool {
        (self.sequence.wrapping_sub(other.sequence) as i32) > 0
    }
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The common CRC-32, one bit at a time. The records are too short to need a table.
pub fn crc32(data: &[u8]) -> u32 {
    !crc32_add(u32::MAX, data)
}

/// Goes on with a CRC-32 that began with all ones. At its end, all bits are turned around.
pub(crate) fn crc32_add(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_published_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn a_bootloader_says_its_number() {
        let bytes = |mark: [u32; 3]| {
            let mut bytes = [0; BOOTLOADER_MARK_LEN];
            for (to, word) in bytes.chunks_mut(4).zip(mark) {
                to.copy_from_slice(&word.to_ne_bytes());
            }
            bytes
        };
        for number in [0, 1, 7, u32::MAX] {
            let mark = bytes(bootloader_mark(number));
            assert_eq!(bootloader_number(&mark), number);
            for bit in 0..mark.len() * 8 {
                let mut damaged = mark;
                damaged[bit / 8] ^= 1 << (bit % 8);
                assert_eq!(bootloader_number(&damaged), 0, "bit {bit}");
            }
        }
        // An old bootloader has something else there.
        assert_eq!(bootloader_number(&[0; 12]), 0);
        assert_eq!(bootloader_number(&[0xFF; 12]), 0);
        assert_eq!(bootloader_number(b"bootloader {"), 0);
    }

    #[test]
    fn sequence_survives_a_wrap() {
        let old = Selection::new(u32::MAX, Slot::A);
        let new = Selection::new(0, Slot::B);
        assert!(new.is_newer_than(&old));
        assert!(!old.is_newer_than(&new));
    }
}
