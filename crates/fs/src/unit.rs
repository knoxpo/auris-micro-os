//! Units: the smallest pieces that are written, each with its own check. And which blocks are
//! used. A unit has a number, counted from the start of the volume.

use crate::{DiskError, DiskInfo, Error, Result, Volume};

const UNIT_BITS: u32 = 8;
#[cfg(not(feature = "large-units"))]
const UNIT_MAX: usize = 256;
#[cfg(feature = "large-units")]
const UNIT_MAX: usize = 512;
/// The mark at the end of a unit says that the unit was complete. Before it is the check.
const MARK: usize = 4;
const TRAILER: usize = 4 + MARK;
/// The most blocks that a volume can have in this version of the code.
pub const MAX_BLOCKS: usize = 512;
/// The number of no block and of no unit.
pub const NONE: u32 = u32::MAX;

/// Stands before the number of a file in the check of its units. No log gets this number.
pub const DATA: u32 = 0xFFFF_0000;

pub type Unit = [u8; UNIT_MAX];
pub const EMPTY_UNIT: Unit = [0; UNIT_MAX];

pub fn word(b: &[u8], at: usize) -> u32 {
    let bytes = b.get(at..).and_then(|b| b.first_chunk());
    bytes.map_or(0, |b| u32::from_le_bytes(*b))
}

/// The power of two that is not smaller than `n`.
fn bits(n: u32) -> u32 {
    (0..31).find(|b| 1 << b >= n).unwrap_or(31)
}

/// Copies as much as both have. Has no way to panic, which would take room.
pub fn copy(to: &mut [u8], from: &[u8]) {
    for (to, from) in to.iter_mut().zip(from) {
        *to = *from;
    }
}

/// The sizes of a volume, and the unit that was read last.
#[repr(C)]
pub struct Units {
    pub blocks: u32,
    /// The units in a block, as a power of two.
    pub per_block_bits: u32,
    unit_bits: u32,
    /// Whether complete units of the log get a mark.
    pub marks: bool,
    at: u32,
    tag: u32,
    pub buf: Unit,
}

impl Units {
    pub const EMPTY: Self = Self {
        blocks: 0,
        per_block_bits: 0,
        unit_bits: UNIT_BITS,
        marks: false,
        at: NONE,
        tag: 0,
        buf: EMPTY_UNIT,
    };

    pub fn start(&mut self, info: &DiskInfo) -> Result<()> {
        self.blocks = 0;
        self.at = NONE;
        let needed = info.write_unit.max(info.read_unit).max(1 << UNIT_BITS);
        self.unit_bits = bits(needed);
        // Where a cut can leave bits that are not sure, the marks are needed.
        let no_marks = info.erases && info.write_unit > MARK as u32;
        if needed as usize > UNIT_MAX || needed != 1 << self.unit_bits || no_marks {
            return Err(Error::Unsupported);
        }
        let block = info.erase_unit.max(2 * needed);
        let block_bits = bits(block);
        self.per_block_bits = block_bits - self.unit_bits;
        if block != 1 << block_bits {
            return Err(Error::Unsupported);
        }
        // More than fits a `u32` is too large in any case.
        let units = u32::try_from(info.size >> UNIT_BITS).unwrap_or(NONE);
        let blocks = units >> (block_bits - UNIT_BITS);
        if blocks < 8 {
            return Err(Error::TooSmall);
        }
        if blocks > MAX_BLOCKS as u32 || block_bits > 21 {
            return Err(Error::TooLarge);
        }
        self.blocks = blocks;
        self.marks = info.erases;
        Ok(())
    }

    pub fn unit_bits(&self) -> u32 {
        // The compiler makes smaller code if it knows the size.
        if UNIT_MAX == 1 << UNIT_BITS {
            UNIT_BITS
        } else {
            self.unit_bits
        }
    }

    fn unit(&self) -> usize {
        UNIT_MAX.min(1 << self.unit_bits())
    }

    /// The bytes that a unit holds for its user.
    pub fn content(&self) -> usize {
        self.unit() - TRAILER
    }

    pub fn block_bits(&self) -> u32 {
        self.per_block_bits + self.unit_bits()
    }

    pub fn per_block(&self) -> u32 {
        1 << self.per_block_bits
    }

    pub fn first_of(&self, block: u32) -> u32 {
        block << self.per_block_bits
    }

    pub fn block_of(&self, at: u32) -> u32 {
        at >> self.per_block_bits
    }

    pub fn is_last(&self, at: u32) -> bool {
        self.is_first(at.wrapping_add(1))
    }

    pub fn is_first(&self, at: u32) -> bool {
        at & (self.per_block() - 1) == 0
    }

    fn position(&self, at: u32) -> u64 {
        // At most 512 blocks of 2 MiB.
        (at << self.unit_bits()).into()
    }

    /// The check of a unit covers its place and what it belongs to, so a unit that is old or
    /// in the wrong place is refused.
    fn check(&self, unit: &Unit, at: u32, tag: u32) -> u32 {
        let mut crc = !0;
        for word in [tag, at] {
            crc = crc32(crc, &word.to_le_bytes());
        }
        !crc32(crc, &unit[..self.content()])
    }

    pub fn is_good(&self, at: u32, tag: u32) -> bool {
        word(&self.buf, self.content()) == self.check(&self.buf, at, tag)
    }

    pub fn mark_word(&self) -> u32 {
        word(&self.buf, self.content() + 4)
    }

    /// Whether the unit in `buf` was complete once. A cut may leave only a part of the mark,
    /// and a bit may turn with age, so most bits decide.
    pub fn is_marked(&self) -> bool {
        self.marks && ones(self.mark_word()) <= 16
    }

    pub fn is_blank(&self) -> bool {
        self.buf[..self.unit()].iter().all(|&b| b == 0xFF)
    }

    /// How much of a unit is written first. The mark follows alone.
    fn written_length(&self) -> usize {
        self.unit() - if self.marks { MARK } else { 0 }
    }
}

impl Volume<'_> {
    /// Reads a unit into `units.buf` without looking at its check.
    pub(crate) fn raw(&mut self, at: u32) -> Result<()> {
        let units = &mut self.fs.units;
        units.at = NONE;
        if units.block_of(at) >= units.blocks {
            return Err(Error::Damaged);
        }
        let (position, unit) = (units.position(at), units.unit());
        Ok(self.disk.read(position, &mut units.buf[..unit])?)
    }

    /// Brings a good unit into `units.buf`. The tag is the number of its log, or that of its
    /// file with [`DATA`].
    pub(crate) fn load(&mut self, at: u32, tag: u32) -> Result<()> {
        if self.fs.units.at != at || self.fs.units.tag != tag {
            self.raw(at)?;
            if !self.fs.units.is_good(at, tag) {
                return Err(Error::Damaged);
            }
            (self.fs.units.at, self.fs.units.tag) = (at, tag);
        }
        Ok(())
    }

    /// Adds the check to `writer.unit` and writes it. Then reads it back.
    pub(crate) fn store(&mut self, at: u32, tag: u32) -> Result<()> {
        let unit = &mut self.fs.writer.unit;
        let content = self.fs.units.content();
        let crc = self.fs.units.check(unit, at, tag);
        let trailer = u64::from(crc) | 0xFFFF_FFFF << 32;
        copy(&mut unit[content..], &trailer.to_le_bytes());
        let length = self.fs.units.written_length();
        let position = self.fs.units.position(at);
        self.disk.write(position, &unit[..length])?;
        self.raw(at)?;
        if self.fs.units.buf[..length] != self.fs.writer.unit[..length] {
            return Err(DiskError::NotKept.into());
        }
        (self.fs.units.at, self.fs.units.tag) = (at, tag);
        Ok(())
    }

    /// Says for all time that this unit was complete.
    pub(crate) fn mark(&mut self, at: u32) -> Result<()> {
        if self.fs.units.marks {
            self.sync_disk()?;
            let end = self.fs.units.position(at + 1);
            self.disk.write(end - MARK as u64, &[0; MARK])?;
        }
        Ok(())
    }

    /// Writes the unit in `buf` again to the place that it came from. Bits that a cut left
    /// between 0 and 1 are sure then.
    pub(crate) fn rewrite(&mut self, at: u32) -> Result<()> {
        let units = &self.fs.units;
        let length = units.written_length();
        Ok(self.disk.write(units.position(at), &units.buf[..length])?)
    }

    /// Makes a unit useless. Flash can do that without an erase. The mark stays as it is. This
    /// needs no `sync` of its own: whatever builds on it erases a block or writes a mark first.
    pub(crate) fn retire(&mut self, at: u32) -> Result<()> {
        self.fs.units.at = NONE;
        self.fs.units.buf.fill(0);
        match self.rewrite(at) {
            // A few bits that stay as they are do not make it good again.
            Err(Error::DiskNotKept) => Ok(()),
            result => result,
        }
    }

    /// Erases the block that starts with this unit. Then looks whether it is empty: something old
    /// in it could look like damage later.
    pub(crate) fn erase(&mut self, at: u32) -> Result<()> {
        let units = &mut self.fs.units;
        units.at = NONE;
        self.disk
            .erase(units.position(at), 1 << units.block_bits())?;
        self.sync_disk()?;
        for n in 0..self.fs.units.per_block() {
            if self.fs.units.marks {
                self.raw(at + n)?;
                if !self.fs.units.is_blank() {
                    return Err(Error::DiskNotKept);
                }
            }
        }
        Ok(())
    }

    /// Overwrites an erased block with zeros, and looks whether they are there. So each bit was
    /// both 1 and 0.
    pub(crate) fn clear(&mut self, block: u32) -> Result<()> {
        for n in 0..self.fs.units.per_block() {
            let at = self.fs.units.first_of(block) + n;
            self.retire(at)?;
            self.raw(at)?;
            let length = self.fs.units.written_length();
            if self.fs.units.buf[..length].iter().any(|&b| b != 0) {
                return Err(DiskError::NotKept.into());
            }
        }
        Ok(())
    }

    pub(crate) fn sync_disk(&mut self) -> Result<()> {
        Ok(self.disk.sync()?)
    }
}

/// The usual CRC-32. A table would be faster, and larger.
pub fn crc32(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1) * 0xEDB8_8320);
        }
    }
    crc
}

/// How many bits are set. The chip has no instruction for it, and this is smaller than what the
/// compiler has.
#[inline(never)]
fn ones(mut word: u32) -> u32 {
    let mut n = 0;
    while word != 0 {
        n += word & 1;
        word >>= 1;
    }
    n
}

/// One bit for each block.
#[derive(Clone, Copy)]
pub struct Map([u32; MAX_BLOCKS / 32]);

impl Map {
    pub const EMPTY: Self = Self([0; MAX_BLOCKS / 32]);
    pub const FULL: Self = Self([!0; MAX_BLOCKS / 32]);

    /// A block that is too far away counts as used.
    #[inline(never)] // Smaller.
    pub fn has(&self, block: u32) -> bool {
        let word = self.0.get(block as usize / 32);
        word.is_none_or(|word| word >> (block % 32) & 1 != 0)
    }

    pub fn count(&self) -> u32 {
        self.0.iter().map(|&word| ones(word)).sum()
    }

    pub fn set(&mut self, block: u32, on: bool) {
        let word = &mut self.0[block as usize / 32 % (MAX_BLOCKS / 32)];
        let bit = 1 << (block % 32);
        *word = if on { *word | bit } else { *word & !bit };
    }

    pub fn remove(&mut self, other: &Self) {
        for (word, other) in self.0.iter_mut().zip(&other.0) {
            *word &= !other;
        }
    }

    /// Adds what is in `now` but was not in `before`.
    pub fn add_new(&mut self, now: &Self, before: &Self) {
        for (word, (now, before)) in self.0.iter_mut().zip(now.0.iter().zip(&before.0)) {
            *word |= now & !before;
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
