//! Flash for threads, while the kernel runs.

#[cfg(feature = "sleep")]
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_boot::Flash;
use auris_chip_esp32::{
    LAYOUT, VOLUMES,
    flash::{FlashError, RomFlash},
};
use auris_fs::{DiskError, FlashDisk};
use auris_kernel::{ThreadCx, flash_window};

/// Splits the work into flash windows, one per page or sector, so that other threads and
/// interrupts run in between. Threads that are less urgent than this one do not: use the pause
/// of `auris_boot::RegionFlash` for that.
pub struct WindowedFlash<'a> {
    cx: &'a ThreadCx,
    flash: RomFlash,
}

/// The ROM works in pages of this size.
const PAGE: usize = 256;

impl<'a> WindowedFlash<'a> {
    /// A window keeps the promise about interrupts that [`RomFlash::new`] asks for. No other
    /// thread runs in it, so several threads may each have one of these.
    pub fn new(cx: &'a ThreadCx, flash: RomFlash) -> Self {
        Self { cx, flash }
    }

    /// How large the chip itself says that it is.
    pub fn chip_size(&mut self) -> Option<u32> {
        let mut size = None;
        let _ = self.window(&mut |flash| {
            size = flash.chip_size();
            Ok(())
        });
        size
    }

    /// The only place that opens a window. The compiler makes each one large, and this package is in
    /// instruction RAM.
    #[inline(never)]
    fn window(
        &mut self,
        work: &mut dyn FnMut(&mut RomFlash) -> Result<(), FlashError>,
    ) -> Result<(), FlashError> {
        flash_window(self.cx, || work(&mut self.flash))
    }
}

impl Flash for WindowedFlash<'_> {
    type Error = FlashError;

    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, FlashError> {
        auris_chip_esp32::image::loadable(self, offset, length)
    }

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), FlashError> {
        // As a whole first, so that a refused operation does nothing.
        self.flash.check(offset, buf.len(), 4)?;
        for (at, part) in (offset..).step_by(PAGE).zip(buf.chunks_mut(PAGE)) {
            self.window(&mut |flash| flash.read(at, part))?;
        }
        Ok(())
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), FlashError> {
        self.flash.check(offset, data.len(), 4)?;
        #[cfg(feature = "sleep")]
        let _under_way = UnderWay::begin();
        for (at, part) in (offset..).step_by(PAGE).zip(data.chunks(PAGE)) {
            self.window(&mut |flash| flash.program(at, part))?;
        }
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
        #[cfg(feature = "sleep")]
        let _under_way = UnderWay::begin();
        self.window(&mut |flash| flash.erase_sector(offset))
    }
}

/// How many threads are in the middle of a write or an erase. Between two pages, another one can run.
#[cfg(feature = "sleep")]
static WRITES: AtomicU32 = AtomicU32::new(0);

#[cfg(feature = "sleep")]
struct UnderWay;

#[cfg(feature = "sleep")]
impl UnderWay {
    fn begin() -> Self {
        WRITES.fetch_add(1, Relaxed);
        Self
    }
}

#[cfg(feature = "sleep")]
impl Drop for UnderWay {
    fn drop(&mut self) {
        WRITES.fetch_sub(1, Relaxed);
    }
}

/// Whether a write or an erase has begun and not ended, so that the chip must not sleep. A change that takes
/// several of them can still be cut in between. Whoever makes one is prepared for that, because the power
/// can go at any time.
#[cfg(feature = "sleep")]
pub fn is_writing() -> bool {
    WRITES.load(Relaxed) != 0
}

/// The disk for volumes in flash. It does not name the type of the flash: everything with the name of
/// this package in it goes to instruction RAM, and a disk has no need for that.
pub type VolumesDisk<'a, P> = FlashDisk<&'a mut (dyn Flash<Error = FlashError> + 'a), P>;

/// The part of flash for volumes, as a disk. Nothing of the system is on it: not the bootloader, the
/// slots and the slot choice, not settings, crash records or the progress of an update.
///
/// `Outside` if the layout has no such part, or if the chip is too small for it.
///
/// Several threads may each have one of these, for volumes that are apart, and use settings and
/// updates at the same time: each window belongs to one of them. While a window is open, only
/// interrupt handlers in RAM run. Between two windows, more urgent threads do. The others only run
/// while `pause` sleeps, which comes after each sector that was erased or completed.
pub fn volumes<'a, P: FnMut()>(
    flash: &'a mut WindowedFlash,
    pause: P,
) -> Result<VolumesDisk<'a, P>, DiskError> {
    let region = VOLUMES.ok_or(DiskError::Outside)?;
    // Behind the end of a chip comes its start again, so this must be sure.
    match flash.chip_size() {
        Some(size) if size >= region.end => {}
        _ => return Err(DiskError::Outside),
    }
    Ok(FlashDisk::new(flash, region, LAYOUT.sector_size, pause))
}
