//! Faults made on purpose, one per run, to show that the checks notice them. A run with one of them
//! can never end as passed.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::work;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Takes the kernel's alarm away while everyone sleeps.
    Alarm = 1,
    /// Counts a semaphore release that never happened.
    Permit = 2,
    /// Masks all interrupts for 2 ms.
    Masked = 3,
    /// Overruns the stack of a thread.
    Stack = 4,
    /// Sends a queue item twice.
    Item = 5,
    /// Keeps one wake-up from its waiter: a permit, a queue item, a notification, or flags from an
    /// interrupt, or a permit from another thread.
    LostPermit = 6,
    LostItem = 7,
    LostNotification = 8,
    LostFlags = 9,
    LostTimedPermit = 10,
}
pub const COUNT: u32 = 10;

/// The number of the fault that this run makes, or 0.
pub static WANTED: AtomicU32 = AtomicU32::new(0);
static MADE: AtomicBool = AtomicBool::new(false);

/// Whether to make this fault now. True only once, after a few good epochs.
pub fn due(fault: Fault) -> bool {
    WANTED.load(Relaxed) == fault as u32
        && work::EPOCH.load(Relaxed) >= 3
        && (fault != Fault::Alarm || work::QUIET.load(Relaxed))
        && !MADE.swap(true, Relaxed)
}
