//! Parts of flash, and a view that cannot leave one.

use crate::Flash;

/// A part of flash, from `start` up to but not including `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub start: u32,
    pub end: u32,
}

/// Why a flash operation was refused. Nothing was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeError {
    /// Part of it is outside the allowed region.
    Outside,
    /// The offset or the length is not a multiple of what the operation needs.
    Misaligned,
}

impl Region {
    pub const fn new(start: u32, end: u32) -> Self {
        assert!(start < end);
        Self { start, end }
    }

    pub const fn size(&self) -> u32 {
        self.end - self.start
    }

    /// Whether an operation of `length` bytes at `offset` stays inside, in whole `unit`s.
    pub fn check(&self, offset: u32, length: usize, unit: u32) -> Result<(), RangeError> {
        let inside =
            offset >= self.start && offset <= self.end && length <= (self.end - offset) as usize;
        if !inside {
            Err(RangeError::Outside)
        } else if !offset.is_multiple_of(unit) || !length.is_multiple_of(unit as usize) {
            Err(RangeError::Misaligned)
        } else {
            Ok(())
        }
    }
}

/// Flash that ends at the borders of one region, for the update service and for storage.
///
/// Offsets are still from the start of flash, so everything that works with [`Flash`] works
/// here too. It reads back what it writes. After each erased or completed sector it calls
/// `pause`, where a thread can sleep so that less urgent ones run too.
pub struct RegionFlash<'a, F, P> {
    flash: &'a mut F,
    region: Region,
    sector_size: u32,
    pause: P,
}

impl<'a, F: Flash, P: FnMut()> RegionFlash<'a, F, P> {
    pub fn new(flash: &'a mut F, region: Region, sector_size: u32, pause: P) -> Self {
        Self {
            flash,
            region,
            sector_size,
            pause,
        }
    }

    fn check<E>(&self, offset: u32, length: usize, unit: u32) -> Result<(), RegionError<E>> {
        self.region
            .check(offset, length, unit)
            .map_err(RegionError::Refused)
    }

    fn kept(&mut self, offset: u32, data: &[u8]) -> Result<bool, F::Error> {
        let mut back = [0; 256];
        for (at, part) in (offset..).step_by(back.len()).zip(data.chunks(back.len())) {
            let back = &mut back[..part.len()];
            self.flash.read(at, back)?;
            if back != part {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionError<E> {
    Refused(RangeError),
    /// Flash does not hold what was written: it was not erased before, or it is worn out.
    NotKept,
    Flash(E),
}

impl<E> From<E> for RegionError<E> {
    fn from(e: E) -> Self {
        RegionError::Flash(e)
    }
}

impl<F: Flash, P: FnMut()> Flash for RegionFlash<'_, F, P> {
    type Error = RegionError<F::Error>;

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
        self.check(offset, buf.len(), 4)?;
        Ok(self.flash.read(offset, buf)?)
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error> {
        self.check(offset, data.len(), 4)?;
        let (mut at, mut data) = (offset, data);
        while !data.is_empty() {
            let to_border = self.sector_size - at % self.sector_size;
            let (part, rest) = data.split_at(data.len().min(to_border as usize));
            self.flash.program(at, part)?;
            if !self.kept(at, part)? {
                return Err(RegionError::NotKept);
            }
            if part.len() == to_border as usize {
                (self.pause)();
            }
            at += part.len() as u32;
            data = rest;
        }
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), Self::Error> {
        self.check(offset, self.sector_size as usize, self.sector_size)?;
        self.flash.erase_sector(offset)?;
        (self.pause)();
        Ok(())
    }

    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, Self::Error> {
        self.check(offset, length as usize, 4)?;
        Ok(self.flash.loadable(offset, length)?)
    }
}
