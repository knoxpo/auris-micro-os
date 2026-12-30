//! What the idle thread does in a program with light sleep.

use core::{
    mem::transmute,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};

static WORK: AtomicPtr<()> = AtomicPtr::new(null_mut());

/// The idle thread calls `work` again and again from now on, instead of waiting for an interrupt. It has 2
/// KiB of stack. `work` has to wait itself if it has nothing to do, with [`wait`].
pub fn set(work: fn()) {
    WORK.store(work as *mut (), Relaxed);
}

pub(crate) fn instead() -> bool {
    let work = WORK.load(Relaxed);
    if work.is_null() {
        return false;
    }
    // SAFETY: only `set` writes it, with a function of this type.
    unsafe { transmute::<*mut (), fn()>(work)() };
    true
}

/// Waits for an interrupt. In [`auris_chip_esp32::cpu::masked`], nothing gets lost between a look at the state
/// of the system and this: an interrupt that came meanwhile ends it at once.
///
/// Every interrupt is allowed afterwards, until the caller ends its section.
#[inline(always)]
pub fn wait() {
    // SAFETY: only the idle thread calls this, and it holds nothing.
    unsafe { core::arch::asm!("waiti 0") };
}
