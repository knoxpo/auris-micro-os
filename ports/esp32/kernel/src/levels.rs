//! Lets a thread wait until a pin has a level. That also ends light sleep.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_chip_esp32::{
    interrupt::Source,
    pin::{self, Pin},
};
use auris_kernel::{Deadline, EventFlags, ThreadCx, TimedOut, Wait};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::in_interrupt;

/// Pins 0 to 31, and the others.
static SEEN: [EventFlags; 2] = [const { EventFlags::new() }; 2];

/// Blocks the thread until the pin has this level. If it has it already, that is at once. Only one thread may
/// wait for a pin, and nothing else may use `Source::PINS`.
pub fn wait(cx: &ThreadCx, pin: Pin, high: bool, deadline: Deadline) -> Result<(), TimedOut> {
    static CONNECTED: AtomicBool = AtomicBool::new(false);
    if !CONNECTED.swap(true, Relaxed) {
        interrupt::connect(Source::PINS, Level::One, on_level);
    }
    let (group, bit) = (usize::from(pin.number() / 32), 1 << (pin.number() % 32));
    SEEN[group].clear(bit);
    pin.await_level(high);
    let result = SEEN[group].wait(cx, Wait::Any(bit), deadline);
    pin.ignore();
    result.map(drop)
}

/// In flash, like the handler of the I2C buses: whoever waits is in flash too.
#[unsafe(link_section = ".text.levels_handler")]
fn on_level() {
    let pins = pin::take_levels();
    // SAFETY: this is the handler of an interrupt of level 1.
    unsafe {
        in_interrupt(|cx| {
            SEEN[0].set_from_isr(cx, pins as u32);
            SEEN[1].set_from_isr(cx, (pins >> 32) as u32);
        })
    }
}
