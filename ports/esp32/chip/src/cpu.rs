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

/// Which core runs this: 0 or 1.
#[cfg(feature = "second-core")]
#[inline(always)]
pub fn number() -> usize {
    let id: u32;
    // SAFETY: only reads a register. The two cores have the numbers CDCD and ABAB, so this bit differs.
    unsafe { asm!("rsr.prid {0}", out(reg) id, options(pure, nomem, nostack)) };
    (id >> 13 & 1) as usize
}

/// Runs `work` with every interrupt of level 1 to 3 masked. Keep it to a few instructions. Level 4 stays open
/// for the repair of fault 3.15, whose handler uses nothing of a program.
#[cfg(feature = "second-core")]
#[inline(always)]
#[track_caller]
pub fn masked<R>(work: impl FnOnce() -> R) -> R {
    let state = mask();
    let result = work();
    // SAFETY: from `mask` above.
    unsafe { restore(state) };
    result
}

/// Runs `work` with every interrupt of level 1 to 5 masked. Keep it to a few instructions.
#[cfg(not(feature = "second-core"))]
#[inline(always)]
pub fn masked<R>(work: impl FnOnce() -> R) -> R {
    masked_whole(work)
}

/// Runs `work` with every interrupt of level 1 to 5 masked. With two cores, only for what no interrupt at all
/// may come into, because it also holds up the repair of fault 3.15.
#[inline(always)]
#[cfg_attr(feature = "second-core", track_caller)]
pub(crate) fn masked_whole<R>(work: impl FnOnce() -> R) -> R {
    #[cfg(feature = "second-core")]
    crate::second_core::only_core_0();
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
#[cfg_attr(feature = "second-core", track_caller)]
pub fn mask() -> u32 {
    #[cfg(feature = "second-core")]
    crate::second_core::only_core_0();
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
