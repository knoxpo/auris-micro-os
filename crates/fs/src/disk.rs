use crate::Error;

/// What a driver writes. All positions are from the start of the volume.
pub trait Disk {
    fn info(&mut self) -> Result<DiskInfo, DiskError>;
    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError>;
    /// Where [`DiskInfo::erases`] is set, this can only turn 1 bits into 0.
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError>;
    /// Prepares whole erase units for writing. After this, nothing of what was there can be
    /// read any more. That also holds for disks that could write without it, such as cards:
    /// otherwise an old log could look like the rest of a new one.
    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError>;
    /// When this returns, everything written before is kept, before anything written later.
    /// The promises about power cuts are only as good as the disk is at this.
    fn sync(&mut self) -> Result<(), DiskError>;
}

/// The units are powers of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskInfo {
    pub size: u64,
    pub read_unit: u32,
    /// With 4 or less, one unit of the format is written in two steps, and so damage of the
    /// newest change is told apart from a power cut.
    pub write_unit: u32,
    /// The size of one block of the file system. On a disk that does not erase, the size that
    /// it handles best.
    pub erase_unit: u32,
    /// Has to be erased before it is written, and reads as ones then.
    pub erases: bool,
}

/// One type for all disks, so that the file system is in a program only once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum DiskError {
    /// The position is behind the end.
    Outside = 1,
    /// The position or the length does not fit the units.
    Misaligned,
    /// The disk did not keep what was written.
    NotKept,
    /// The device was removed.
    Gone,
    /// Anything else that the driver reports.
    Failed,
}

impl From<DiskError> for Error {
    fn from(error: DiskError) -> Self {
        // The numbers are the same, so this takes no code.
        match error {
            DiskError::Outside => Self::DiskOutside,
            DiskError::Misaligned => Self::DiskMisaligned,
            DiskError::NotKept => Self::DiskNotKept,
            DiskError::Gone => Self::DiskGone,
            DiskError::Failed => Self::DiskFailed,
        }
    }
}

/// A disk in RAM. It keeps the rules of flash, so that raw access behaves the same on both.
pub struct RamDisk<'a>(&'a mut [u8]);

impl<'a> RamDisk<'a> {
    pub const WRITE: usize = 4;
    pub const BLOCK: usize = 512;

    pub fn new(memory: &'a mut [u8]) -> Self {
        Self(memory)
    }

    fn part(&mut self, at: u64, length: u64, unit: usize) -> Result<&mut [u8], DiskError> {
        // The memory is smaller than 4 GiB, and a larger position does not become a small one.
        let at = usize::try_from(at).map_err(|_| DiskError::Outside)?;
        let length = usize::try_from(length).map_err(|_| DiskError::Outside)?;
        if (at | length) & (unit - 1) != 0 {
            return Err(DiskError::Misaligned);
        }
        self.0
            .get_mut(at..)
            .and_then(|m| m.get_mut(..length))
            .ok_or(DiskError::Outside)
    }
}

impl Disk for RamDisk<'_> {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(DiskInfo {
            size: self.0.len() as u64,
            read_unit: 1,
            write_unit: Self::WRITE as u32,
            erase_unit: Self::BLOCK as u32,
            erases: true,
        })
    }

    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let from = self.part(at, buf.len() as u64, 1)?;
        for (to, from) in buf.iter_mut().zip(from) {
            *to = *from;
        }
        Ok(())
    }

    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError> {
        let mut kept = true;
        let to = self.part(at, data.len() as u64, Self::WRITE)?;
        for (to, new) in to.iter_mut().zip(data) {
            *to &= new;
            kept &= *to == *new;
        }
        if kept {
            Ok(())
        } else {
            Err(DiskError::NotKept)
        }
    }

    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError> {
        self.part(at, length, Self::BLOCK)?.fill(0xFF);
        Ok(())
    }

    fn sync(&mut self) -> Result<(), DiskError> {
        Ok(())
    }
}
