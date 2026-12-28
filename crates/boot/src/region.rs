//! Parts of flash, and a view that cannot leave the ones it was made for.

use crate::{Flash, Layout, Slot};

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

    /// Whether any of these bytes is in the region.
    fn touches(&self, offset: u32, length: usize) -> bool {
        offset < self.end && length > self.start.saturating_sub(offset) as usize
    }
}

/// A pause comes at each multiple of this many bytes that a read reaches. It is a power of two.
pub const READ_BEFORE_PAUSE: u32 = 16 * 1024;

/// Flash that ends at the borders of one region, or of the `N` regions that an update needs.
///
/// Offsets are still from the start of flash, so everything that works with [`Flash`] works
/// here too. It reads back what it writes. After each erased or completed sector, and each time that
/// a read gets past [`READ_BEFORE_PAUSE`], it calls `pause`, where a thread can sleep so that less
/// urgent ones run too.
pub struct RegionFlash<'a, F, P, const N: usize = 1> {
    flash: &'a mut F,
    /// Each operation has to fit into one of them.
    regions: [Region; N],
    /// May be read. Never written or erased, even if one of `regions` covers it by mistake.
    read_only: Option<Region>,
    sector_size: u32,
    pause: P,
}

impl<'a, F: Flash, P: FnMut()> RegionFlash<'a, F, P> {
    pub fn new(flash: &'a mut F, region: Region, sector_size: u32, pause: P) -> Self {
        Self {
            flash,
            regions: [region],
            read_only: None,
            sector_size,
            pause,
        }
    }
}

impl<'a, F: Flash, P: FnMut()> RegionFlash<'a, F, P, 4> {
    /// What an update may change: the slot that is not `running`, the slot choice and
    /// `progress`. The running slot can only be read. A device that has only one slot, or no place for
    /// the progress, cannot update itself, so there nothing can be written.
    pub fn for_update(
        flash: &'a mut F,
        layout: &Layout,
        running: Slot,
        progress: Option<Region>,
        pause: P,
    ) -> Self {
        let sector = |start| Region::new(start, start + layout.sector_size);
        let regions = match (&layout.slot_b, progress) {
            (Some(slot_b), Some(progress)) => {
                let [first, second] = slot_b.selection.map(sector);
                [layout.slot_region(running.other()), progress, first, second]
            }
            // Nothing fits into these.
            _ => [Region { start: 0, end: 0 }; 4],
        };
        Self {
            flash,
            regions,
            read_only: Some(layout.slot_region(running)),
            sector_size: layout.sector_size,
            pause,
        }
    }
}

impl<F: Flash, P: FnMut(), const N: usize> RegionFlash<'_, F, P, N> {
    fn check<E>(
        &self,
        writes: bool,
        offset: u32,
        length: usize,
        unit: u32,
    ) -> Result<(), RegionError<E>> {
        let closed = |region: Region| writes && region.touches(offset, length);
        if self.read_only.is_some_and(closed) {
            return Err(RegionError::Refused(RangeError::Outside));
        }
        let outside = Err(RangeError::Outside);
        // At most one region can hold the operation, and that one knows whether it is aligned.
        (self.regions.iter().chain(&self.read_only))
            .map(|region| region.check(offset, length, unit))
            .find(|result| *result != outside)
            .unwrap_or(outside)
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

impl<F: Flash, P: FnMut(), const N: usize> Flash for RegionFlash<'_, F, P, N> {
    type Error = RegionError<F::Error>;

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
        self.check(false, offset, buf.len(), 4)?;
        self.flash.read(offset, buf)?;
        // A hash over a whole slot takes about a second.
        let end = offset + buf.len() as u32;
        if offset / READ_BEFORE_PAUSE != end / READ_BEFORE_PAUSE {
            (self.pause)();
        }
        Ok(())
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error> {
        self.check(true, offset, data.len(), 4)?;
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
        let size = self.sector_size;
        self.check(true, offset, size as usize, size)?;
        self.flash.erase_sector(offset)?;
        (self.pause)();
        Ok(())
    }

    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, Self::Error> {
        self.check(false, offset, length as usize, 4)?;
        Ok(self.flash.loadable(offset, length)?)
    }

    #[cfg(feature = "signed-start")]
    fn start_key(&mut self) -> Option<&mut dyn crate::StartKey> {
        self.flash.start_key()
    }
}
