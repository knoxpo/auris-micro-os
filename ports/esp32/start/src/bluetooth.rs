//! Starts the Bluetooth radio for a program.

use auris_chip_esp32::flash::RomFlash;
use auris_kernel::ThreadCx;
use auris_kernel_esp32::flash::WindowedFlash;
pub use auris_radio_esp32::{HeapUse, Radio, StartError, heap_use, longest_pause};

/// See `auris::bluetooth::start`.
pub fn start(cx: &ThreadCx) -> Result<Radio, StartError> {
    // It keeps its calibration there.
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    Radio::start(cx, &mut flash).map(|(radio, _)| radio)
}
