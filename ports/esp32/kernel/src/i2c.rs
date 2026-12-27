//! Lets a thread sleep while an I2C transfer runs, so that others can use the processor.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_chip_esp32::i2c::{Bus, Wait, on_interrupt};
use auris_kernel::{Deadline, Instant, Semaphore, ThreadCx};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::in_interrupt;

static READY: [Semaphore; 2] = [const { Semaphore::with_max(0, 1) }; 2];
static CONNECTED: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];

/// Whoever waits brings a waker of their own, and that is normally in flash. So these handlers are
/// in flash on purpose, unlike the rest of this package: then the runtime keeps them waiting while
/// flash is written.
#[unsafe(link_section = ".text.i2c_handler")]
fn bus_zero() {
    handle(Bus::Zero);
}

#[unsafe(link_section = ".text.i2c_handler")]
fn bus_one() {
    handle(Bus::One);
}

fn handle(bus: Bus) {
    // SAFETY: only the two handlers above use this, for an interrupt of level 1.
    unsafe {
        in_interrupt(|cx| {
            on_interrupt(bus);
            READY[bus as usize].release_from_isr(cx);
        })
    }
}

/// Connects the interrupt of a bus, if that has not happened yet. [`Sleep`] and async transfers
/// need it.
pub fn connect(bus: Bus) {
    if !CONNECTED[bus as usize].swap(true, Relaxed) {
        let handler = match bus {
            Bus::Zero => bus_zero,
            Bus::One => bus_one,
        };
        interrupt::connect(bus.source(), Level::One, handler);
    }
}

/// Blocks the thread until the bus interrupts. Needs [`connect`].
pub struct Sleep<'a>(pub &'a ThreadCx);

impl Wait for Sleep<'_> {
    fn wait(&mut self, bus: Bus, until: u64) {
        // If the time is over, the transfer notices that itself. A signal that is left from an
        // earlier step only makes it look once more.
        let deadline = Deadline::at(Instant::from_micros(until));
        let _ = READY[bus as usize].acquire(self.0, deadline);
    }
}
