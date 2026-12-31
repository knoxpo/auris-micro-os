//! The one interrupt of the RMT, for pulse capture and 1-Wire: it wakes the thread that waits for the
//! channel.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_chip_esp32::rmt::{RECEIVERS, SOURCE, on_interrupt};
use auris_kernel::{Deadline, Semaphore, ThreadCx};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::in_interrupt;

/// One for each of [`RECEIVERS`].
static READY: [Semaphore; RECEIVERS.len()] = [const { Semaphore::with_max(0, 1) }; RECEIVERS.len()];
static CONNECTED: AtomicBool = AtomicBool::new(false);

/// In flash on purpose, unlike the rest of this package, as the handlers of I2C are. The hardware
/// goes on by itself while flash is written, and only the news about it is late.
#[unsafe(link_section = ".text.rmt_handler")]
fn handle() {
    // SAFETY: only the runtime calls this, for an interrupt of level 1.
    unsafe {
        in_interrupt(|cx| {
            let mut users = on_interrupt();
            while users != 0 {
                READY[users.trailing_zeros() as usize].release_from_isr(cx);
                users &= users - 1;
            }
        })
    }
}

/// Connects the interrupt, if that has not happened yet. The block must be on.
pub(crate) fn connect() {
    if !CONNECTED.swap(true, Relaxed) {
        interrupt::connect(SOURCE, Level::One, handle);
    }
}

/// Blocks the thread until this one of [`RECEIVERS`] interrupts, or until `deadline`. A signal that
/// is left from earlier ends it at once, so whoever waits has to look at the hardware again.
pub(crate) fn wait(cx: &ThreadCx, receiver: usize, deadline: Deadline) {
    let _ = READY[receiver].acquire(cx, deadline);
}
