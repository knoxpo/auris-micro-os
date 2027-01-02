use crate::{Disk, DiskError, DiskInfo};

/// A part of a disk that is a disk itself, with positions from its own start.
///
/// It looks at each call before the disk gets it. What is not completely inside, or does not fit the
/// units, is refused, and the disk does not hear about it.
///
/// Nobody checks that two volumes are apart if each has its own way to the same memory, such as two
/// [`FlashDisk`](crate::FlashDisk)s.
pub struct Volume<D> {
    disk: D,
    start: u64,
    info: DiskInfo,
}

impl<D: Disk> Volume<D> {
    /// The part from `start` on. It has to be on the disk, and to consist of whole erase units, so
    /// that no erase reaches a neighbour.
    pub fn new(mut disk: D, start: u64, size: u64) -> Result<Self, DiskError> {
        let info = disk.info()?;
        for unit in [info.read_unit, info.write_unit, info.erase_unit] {
            info.check(start, size, unit)?;
        }
        let info = DiskInfo { size, ..info };
        Ok(Self { disk, start, info })
    }

    /// Where this is on the disk.
    fn place(&self, at: u64, length: u64, unit: u32) -> Result<u64, DiskError> {
        self.info.check(at, length, unit)?;
        // Never more than the size of the disk.
        Ok(self.start + at)
    }
}

impl<D: Disk> Disk for Volume<D> {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(self.info)
    }

    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let at = self.place(at, buf.len() as u64, self.info.read_unit)?;
        self.disk.read(at, buf)
    }

    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError> {
        let at = self.place(at, data.len() as u64, self.info.write_unit)?;
        self.disk.write(at, data)
    }

    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError> {
        let at = self.place(at, length, self.info.erase_unit)?;
        self.disk.erase(at, length)
    }

    fn sync(&mut self) -> Result<(), DiskError> {
        self.disk.sync()
    }
}
