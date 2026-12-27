//! Units: the smallest pieces that are written, each with its own check. And which blocks are used.

use crate::{Disk, DiskError, DiskInfo, Error, Result};

pub const UNIT_BITS: u32 = 8;
#[cfg(not(feature = "large-units"))]
pub const UNIT_MAX: usize = 256;
#[cfg(feature = "large-units")]
pub const UNIT_MAX: usize = 512;
/// Behind the content of each unit: its check, and the mark that says that it was complete.
pub const TRAILER: usize = 8;
const MARK: usize = 4;
/// The most blocks that a volume can have in this version of the code.
pub const MAX_BLOCKS: usize = 1024;
pub const NO_BLOCK: u32 = 0xFFFF;

/// Stands before the number of a file in the check of its units. No log gets this number.
const DATA: u32 = 0xFFFF_0000;

pub type Unit = [u8; UNIT_MAX];

pub fn half(b: &[u8], at: usize) -> u32 {
    match b.get(at..at + 2) {
        Some(&[a, b]) => u32::from(a) | u32::from(b) << 8,
        _ => 0,
    }
}

pub fn word(b: &[u8], at: usize) -> u32 {
    half(b, at) | half(b, at + 2) << 16
}

/// The place of a unit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub block: u32,
    pub unit: u32,
}

const NOWHERE: Place = Place {
    block: NO_BLOCK,
    unit: 0,
};

/// Reads and writes units, and keeps the one that was read last.
pub struct Units {
    pub blocks: u32,
    pub block_bits: u32,
    #[cfg(feature = "large-units")]
    unit_bits: u32,
    /// Whether complete units of the log get a mark.
    pub marks: bool,
    at: Place,
    tag: u32,
    pub buf: Unit,
}

impl Units {
    pub const fn new() -> Self {
        Self {
            blocks: 0,
            block_bits: 0,
            #[cfg(feature = "large-units")]
            unit_bits: UNIT_BITS,
            marks: false,
            at: NOWHERE,
            tag: 0,
            buf: [0; UNIT_MAX],
        }
    }

    pub fn start(&mut self, info: &DiskInfo) -> Result<()> {
        #[cfg(feature = "large-units")]
        {
            self.unit_bits = info.write_unit.max(1 << UNIT_BITS).trailing_zeros();
        }
        let unit = self.unit() as u32;
        let block = info.erase_unit.max(2 * unit);
        self.block_bits = block.trailing_zeros();
        self.blocks = 0;
        self.at = NOWHERE;
        let blocks = info.size >> self.block_bits;
        let units = info.write_unit.max(info.read_unit);
        if unit > UNIT_MAX as u32 || units > unit || !block.is_power_of_two() {
            return Err(Error::Unsupported);
        }
        if blocks < 8 {
            return Err(Error::TooSmall);
        }
        if blocks > MAX_BLOCKS as u64 || self.block_bits > 21 {
            return Err(Error::TooLarge);
        }
        self.blocks = blocks as u32;
        self.marks = info.erases && info.write_unit <= MARK as u32;
        Ok(())
    }

    pub fn unit_bits(&self) -> u32 {
        #[cfg(feature = "large-units")]
        return self.unit_bits;
        #[cfg(not(feature = "large-units"))]
        UNIT_BITS
    }

    pub fn unit(&self) -> usize {
        1 << self.unit_bits()
    }

    /// The bytes that a unit holds for its user.
    pub fn content(&self) -> usize {
        self.unit() - TRAILER
    }

    /// The units in a block, as a power of two.
    pub fn per_block_bits(&self) -> u32 {
        self.block_bits - self.unit_bits()
    }

    pub fn per_block(&self) -> u32 {
        1 << self.per_block_bits()
    }

    fn position(&self, at: Place) -> u64 {
        // At most 1,024 blocks of 2 MiB.
        u64::from((at.block << self.block_bits) + (at.unit << self.unit_bits()))
    }

    /// The check of a unit covers its place and what it belongs to, so a unit that is old or
    /// in the wrong place is refused.
    fn check(content: &[u8], at: Place, tag: u32) -> u32 {
        let place = at.block << 16 | at.unit;
        let mut crc = !0;
        for word in [tag, place] {
            crc = crc32(crc, &word.to_le_bytes());
        }
        !crc32(crc, content)
    }

    /// Reads a unit without looking at its check.
    pub fn raw(&mut self, disk: &mut dyn Disk, at: Place) -> Result<()> {
        self.at = NOWHERE;
        if at.block >= self.blocks {
            return Err(Error::Damaged);
        }
        let (at, unit) = (self.position(at), self.unit());
        disk.read(at, &mut self.buf[..unit])?;
        Ok(())
    }

    pub fn is_good(&self, at: Place, tag: u32) -> bool {
        let content = self.content();
        word(&self.buf, content) == Self::check(&self.buf[..content], at, tag)
    }

    /// Brings a unit of the log with this number into `buf`.
    pub fn load(&mut self, disk: &mut dyn Disk, at: Place, tag: u32) -> Result<()> {
        if self.at != at || self.tag != tag {
            self.raw(disk, at)?;
            if !self.is_good(at, tag) {
                return Err(Error::Damaged);
            }
            (self.at, self.tag) = (at, tag);
        }
        Ok(())
    }

    /// The same for a unit of a file.
    pub fn load_data(&mut self, disk: &mut dyn Disk, at: Place, id: u32) -> Result<()> {
        self.load(disk, at, DATA | id)
    }

    /// Whether the unit in `buf` was complete once. A cut may leave only a part of the mark,
    /// and a bit may turn with age, so most bits decide.
    pub fn is_marked(&self) -> bool {
        self.mark_word().count_zeros() >= 16
    }

    pub fn mark_word(&self) -> u32 {
        word(&self.buf, self.content() + MARK)
    }

    pub fn is_blank(&self) -> bool {
        self.buf[..self.unit()].iter().all(|&b| b == 0xFF)
    }

    /// How much of a unit is written first. The mark follows alone.
    fn written_length(&self) -> usize {
        self.unit() - if self.marks { MARK } else { 0 }
    }

    /// Adds the check to a unit and writes it. Then reads it back.
    pub fn store(
        &mut self,
        disk: &mut dyn Disk,
        at: Place,
        tag: u32,
        unit: &mut Unit,
    ) -> Result<()> {
        let content = self.content();
        let crc = Self::check(&unit[..content], at, tag);
        let trailer = u64::from(crc) | 0xFFFF_FFFF << 32;
        unit[content..content + TRAILER].copy_from_slice(&trailer.to_le_bytes());
        let length = self.written_length();
        disk.write(self.position(at), &unit[..length])?;
        self.raw(disk, at)?;
        if self.buf[..length] != unit[..length] {
            return Err(DiskError::NotKept.into());
        }
        (self.at, self.tag) = (at, tag);
        Ok(())
    }

    pub fn store_data(
        &mut self,
        disk: &mut dyn Disk,
        at: Place,
        id: u32,
        unit: &mut Unit,
    ) -> Result<()> {
        self.store(disk, at, DATA | id, unit)
    }

    /// Says for all time that this unit was complete.
    pub fn mark(&mut self, disk: &mut dyn Disk, at: Place) -> Result<()> {
        if self.marks {
            disk.sync()?;
            let at = self.position(at) + (self.content() + MARK) as u64;
            disk.write(at, &[0; MARK])?;
        }
        Ok(())
    }

    /// Writes the unit in `buf` again to the place that it came from. Bits that a cut left
    /// between 0 and 1 are sure then.
    pub fn strengthen(&mut self, disk: &mut dyn Disk, at: Place) -> Result<()> {
        let length = self.written_length();
        disk.write(self.position(at), &self.buf[..length])?;
        self.mark(disk, at)
    }

    /// Makes a unit useless. Flash can do that without an erase. The mark stays as it is.
    pub fn retire(&mut self, disk: &mut dyn Disk, at: Place) -> Result<()> {
        self.at = NOWHERE;
        let length = self.written_length();
        self.buf[..length].fill(0);
        disk.write(self.position(at), &self.buf[..length])?;
        Ok(disk.sync()?)
    }

    pub fn erase(&mut self, disk: &mut dyn Disk, block: u32) -> Result<(), DiskError> {
        self.at = NOWHERE;
        disk.erase(
            self.position(Place { block, unit: 0 }),
            1 << self.block_bits,
        )
    }
}

/// The usual CRC-32, four bits at a time.
fn crc32(mut crc: u32, bytes: &[u8]) -> u32 {
    const TABLE: [u32; 16] = {
        let mut table = [0; 16];
        let mut i = 0;
        while i < 16 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 4 {
                crc = crc >> 1 ^ (crc & 1) * 0xEDB8_8320;
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    for &byte in bytes {
        crc ^= u32::from(byte);
        crc = crc >> 4 ^ TABLE[crc as usize & 15];
        crc = crc >> 4 ^ TABLE[crc as usize & 15];
    }
    crc
}

/// One bit for each block.
#[derive(Clone, Copy)]
pub struct Map([u32; MAX_BLOCKS / 32]);

impl Map {
    pub const EMPTY: Self = Self([0; MAX_BLOCKS / 32]);

    pub fn has(&self, block: u32) -> bool {
        self.0
            .get(block as usize / 32)
            .is_some_and(|w| w >> (block % 32) & 1 != 0)
    }

    pub fn set(&mut self, block: u32, on: bool) {
        if let Some(word) = self.0.get_mut(block as usize / 32) {
            let bit = 1 << (block % 32);
            *word = if on { *word | bit } else { *word & !bit };
        }
    }

    pub fn remove(&mut self, other: &Self) {
        for (word, other) in self.0.iter_mut().zip(&other.0) {
            *word &= !other;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_crc_is_the_usual_one() {
        assert_eq!(!super::crc32(!0, b"123456789"), 0xCBF4_3926);
    }
}
