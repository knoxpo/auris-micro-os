use auris_boot::{Flash, RangeError, Region, RegionError, RegionFlash};

use crate::{Disk, DiskError, DiskInfo};

/// One region of the chip's flash as a disk. Position 0 is the start of the region, so nothing
/// outside of it has a position.
///
/// It reads back what it writes. After each sector that it erases or completes, and now and then in a long
/// read, it calls `pause`, where a thread can sleep so that less urgent ones run too.
///
/// `sync` has nothing to do: a [`Flash`] returns when the chip has finished, and each call comes after
/// the one before.
pub struct FlashDisk<F, P> {
    flash: F,
    region: Region,
    sector_size: u32,
    pause: P,
}

impl<F: Flash, P: FnMut()> FlashDisk<F, P> {
    /// It takes any region and does not look at the map of the flash. With a region of the system, it
    /// overwrites that. On the ESP32, `flash::volumes` in `auris-kernel-esp32` gives the right one.
    pub fn new(flash: F, region: Region, sector_size: u32, pause: P) -> Self {
        Self {
            flash,
            region,
            sector_size,
            pause,
        }
    }

    fn facts(&self) -> DiskInfo {
        DiskInfo {
            size: self.region.size().into(),
            // What `Flash` asks for.
            read_unit: 4,
            write_unit: 4,
            erase_unit: self.sector_size,
            erases: true,
        }
    }

    /// Where this is in flash, and the flash itself. That looks at the region once more.
    #[allow(clippy::type_complexity, reason = "it is used only here")]
    fn at(
        &mut self,
        at: u64,
        length: u64,
        unit: u32,
    ) -> Result<(u32, RegionFlash<'_, F, &mut P>), DiskError> {
        self.facts().check(at, length, unit)?;
        // Both fit into 32 bits now, and so does the sum: it is in the region.
        let offset = self.region.start + at as u32;
        let flash = RegionFlash::new(
            &mut self.flash,
            self.region,
            self.sector_size,
            &mut self.pause,
        );
        Ok((offset, flash))
    }
}

fn error<E>(error: RegionError<E>) -> DiskError {
    match error {
        RegionError::Refused(RangeError::Outside) => DiskError::Outside,
        RegionError::Refused(RangeError::Misaligned) => DiskError::Misaligned,
        RegionError::NotKept => DiskError::NotKept,
        RegionError::Flash(_) => DiskError::Failed,
    }
}

impl<F: Flash, P: FnMut()> Disk for FlashDisk<F, P> {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(self.facts())
    }

    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let (offset, mut flash) = self.at(at, buf.len() as u64, 4)?;
        flash.read(offset, buf).map_err(error)
    }

    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError> {
        let (offset, mut flash) = self.at(at, data.len() as u64, 4)?;
        flash.program(offset, data).map_err(error)
    }

    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError> {
        let size = self.sector_size;
        let (offset, mut flash) = self.at(at, length, size)?;
        for n in 0..length as u32 / size {
            flash.erase_sector(offset + n * size).map_err(error)?;
        }
        Ok(())
    }

    fn sync(&mut self) -> Result<(), DiskError> {
        Ok(())
    }
}
