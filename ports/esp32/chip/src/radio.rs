//! Power and clocks of the radio, for the radio driver alone. Wi-Fi and Bluetooth share both.

use crate::{cpu, reg};

const CLOCKS: usize = 0x3FF0_00CC;
const POWER: usize = 0x3FF4_8084;
const POWER_OFF: u32 = 1 << 17;
const ISOLATION: usize = 0x3FF4_8088;
const ISOLATED: u32 = 1 << 28;

/// Switches the radio's part of the chip on, with all of its clocks.
///
/// # Safety
/// The processor's clock must run at 80 MHz or more, and stay as it is from now on.
pub unsafe fn power_on() {
    // SAFETY: nothing else writes these registers. The other bits of the last two keep their value,
    // and no interrupt can change them in between.
    cpu::masked(|| unsafe {
        // All of them, as upstream does. With fewer, the Bluetooth library crashes there.
        reg::write(CLOCKS, !0);
        reg::write(POWER, reg::read(POWER) & !POWER_OFF);
    });
    // 10 us at 240 MHz, for the power to settle.
    cpu::wait(10 * 240);
    // SAFETY: as above.
    cpu::masked(|| unsafe { reg::write(ISOLATION, reg::read(ISOLATION) & !ISOLATED) });
}
