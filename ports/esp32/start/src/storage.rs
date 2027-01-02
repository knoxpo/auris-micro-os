//! The part of flash for volumes, as `auris::storage` uses it.

use auris_chip_esp32::flash::RomFlash;
use auris_fs::{Disk, DiskError, Volume};
use auris_kernel::{Duration, ThreadCx};
use auris_kernel_esp32::flash::{WindowedFlash, volumes};

/// As for the settings: less urgent threads run between two sectors.
const PAUSE: Duration = Duration::from_millis(2);

/// Gives `work` one volume as a disk. `start` is from the start of the part for volumes. Nothing outside of that
/// part can be reached.
#[inline(never)]
pub fn with(
    cx: &ThreadCx,
    start: u32,
    size: u32,
    work: &mut dyn FnMut(&mut dyn Disk),
) -> Result<(), DiskError> {
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let disk = volumes(&mut flash, || cx.sleep(PAUSE))?;
    work(&mut Volume::new(disk, start.into(), size.into())?);
    Ok(())
}
