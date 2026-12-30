//! Flash for threads, while the kernel runs.

#[cfg(feature = "sleep")]
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_boot::Flash;
use auris_chip_esp32::flash::{FlashError, RomFlash};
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
            flash_window(self.cx, || self.flash.read(at, part))?;
        }
        Ok(())
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), FlashError> {
        self.flash.check(offset, data.len(), 4)?;
        #[cfg(feature = "sleep")]
        let _under_way = UnderWay::begin();
        for (at, part) in (offset..).step_by(PAGE).zip(data.chunks(PAGE)) {
            flash_window(self.cx, || self.flash.program(at, part))?;
        }
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
        #[cfg(feature = "sleep")]
        let _under_way = UnderWay::begin();
        flash_window(self.cx, || self.flash.erase_sector(offset))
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
