//! Power and clocks of the radio, for the radio driver alone. Wi-Fi and Bluetooth share both.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::{cpu, reg};

const CLOCKS: usize = 0x3FF0_00CC;
const POWER: usize = 0x3FF4_8084;
const POWER_OFF: u32 = 1 << 17;
const ISOLATION: usize = 0x3FF4_8088;
const ISOLATED: u32 = 1 << 28;

static ON: AtomicBool = AtomicBool::new(false);

/// Whether [`power_on`] was called. From then on, `clock::set` refuses.
pub fn is_on() -> bool {
    ON.load(Relaxed)
}

/// Switches the radio's part of the chip on, with all of its clocks.
///
/// # Safety
/// The processor must run from the PLL, as after `clock::set`.
pub unsafe fn power_on() {
    // SAFETY: nothing else writes these registers. The other bits of the last two keep their value,
    // and no interrupt can change them in between.
    cpu::masked(|| unsafe {
        ON.store(true, Relaxed);
        // All of them, as upstream does. With fewer, the Bluetooth library crashes there.
        reg::write(CLOCKS, !0);
        reg::write(POWER, reg::read(POWER) & !POWER_OFF);
    });
    // At least 10 us, at up to 240 MHz, for the power to settle.
    cpu::wait(10 * 240);
    // SAFETY: as above.
    cpu::masked(|| unsafe { reg::write(ISOLATION, reg::read(ISOLATION) & !ISOLATED) });
}
