//! Flash for threads, while the kernel runs.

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
        for (at, part) in (offset..).step_by(PAGE).zip(data.chunks(PAGE)) {
            flash_window(self.cx, || self.flash.program(at, part))?;
        }
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
        flash_window(self.cx, || self.flash.erase_sector(offset))
    }
}
