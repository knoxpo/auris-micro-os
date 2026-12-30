//! Processor registers that more than one module needs.

use core::arch::asm;

/// The cycle counter. At 240 MHz it wraps after about 18 seconds.
#[inline(always)]
pub fn cycles() -> u32 {
    let n: u32;
    // SAFETY: only reads the counter.
    unsafe { asm!("rsr.ccount {0}", out(reg) n) };
    n
}

/// Runs `work` with every interrupt of level 1 to 5 masked. Keep it to a few instructions.
#[inline(always)]
pub fn masked<R>(work: impl FnOnce() -> R) -> R {
    let state: u32;
    // SAFETY: masks interrupts and puts the old state back. The compiler must assume that memory
    // changes at both, so it moves no access out of `work`.
    unsafe { asm!("rsil {0}, 5", out(reg) state) };
    let result = work();
    // SAFETY: as above.
    unsafe { asm!("wsr.ps {0}", "rsync", in(reg) state) };
    result
}

/// Masks level 1 to 3, as the kernel's critical sections do, for code that cannot pass a closure.
/// Returns the state for [`restore`].
#[inline(always)]
pub fn mask() -> u32 {
    let state: u32;
    // SAFETY: as in `masked`.
    unsafe { asm!("rsil {0}, 3", out(reg) state) };
    state
}

/// Ends [`mask`].
///
/// # Safety
/// `state` must come from the `mask` that this one ends, in the same thread or handler.
#[inline(always)]
pub unsafe fn restore(state: u32) {
    // SAFETY: promised by the caller.
    unsafe { asm!("wsr.ps {0}", "rsync", in(reg) state) };
}

/// The highest interrupt level that cannot interrupt this code. 0 in a thread that masks nothing.
#[inline(always)]
pub fn level() -> u32 {
    let state: u32;
    // SAFETY: only reads the register.
    unsafe { asm!("rsr.ps {0}", out(reg) state) };
    state & 0xF
}

/// Waits at least this many cycles, up to about half of what the counter holds.
#[inline(always)]
pub(crate) fn wait(cycle_count: u32) {
    let start = cycles();
    while cycles().wrapping_sub(start) < cycle_count {}
}

/// Whether an interrupt comes as soon as nothing is masked any more.
#[cfg(feature = "light-sleep")]
pub fn interrupt_waits() -> bool {
    let (arrived, enabled): (u32, u32);
    // SAFETY: only reads the registers.
    unsafe {
        asm!("rsr.interrupt {0}", "rsr.intenable {1}", out(reg) arrived, out(reg) enabled);
    }
    arrived & enabled != 0
}
