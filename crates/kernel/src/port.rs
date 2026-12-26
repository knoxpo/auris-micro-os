//! What the kernel needs from a chip. A port defines each of these functions with
//! `#[unsafe(no_mangle)]` and the exact signature below.
//!
//! In return, the port calls [`on_switch`] when it switches and [`on_alarm`] from its
//! timer interrupt.

use crate::{sched, thread::with};

unsafe extern "Rust" {
    /// Builds the first stack frame of a thread below `top`, so that switching to the
    /// returned stack pointer calls `entry(arg)`. `entry` never returns.
    pub(crate) fn auris_port_first_frame(
        top: *mut u8,
        entry: extern "C" fn(usize) -> !,
        arg: usize,
    ) -> usize;
    /// Leaves the boot stack for good and starts the thread that [`on_switch`] returns.
    pub(crate) fn auris_port_start() -> !;
    /// Asks for a switch. In a thread outside a critical section it happens before this
    /// returns. In an interrupt it happens when the interrupt ends.
    pub(crate) fn auris_port_reschedule();
    /// Masks every interrupt that may call the kernel. Returns the state to restore.
    pub(crate) fn auris_port_enter() -> usize;
    pub(crate) fn auris_port_exit(state: usize);
    /// Microseconds since reset.
    pub(crate) fn auris_port_now() -> u64;
    /// Calls [`on_alarm`] once at this time, or at once if it has passed. `u64::MAX` means
    /// never. Replaces the alarm before.
    pub(crate) fn auris_port_alarm(at: u64);
    /// Waits for the next interrupt.
    pub(crate) fn auris_port_idle();
}

/// Saves the stack pointer of the thread that was running and returns that of the thread
/// to run now. Called by the port with kernel interrupts masked, on a stack that belongs
/// to neither thread or below everything it saved.
///
/// Pass 0 on the very first call, when no thread was running.
pub fn on_switch(old_stack: usize) -> usize {
    with(|core| core.switch(old_stack))
}

/// Wakes threads whose deadline has passed. Returns whether a switch is due.
pub fn on_alarm() -> bool {
    with(|core| {
        let now = now();
        // The port's alarm has gone off, so it has none now.
        core.alarm = u64::MAX;
        core.alarm_stale = true;
        core.expire(now);
        let due = core.switch_due();
        if !due {
            set_alarm(core);
        }
        due
    })
}

/// Whether an interrupt handler made a switch necessary. The port asks before it returns
/// from an interrupt.
pub fn switch_due() -> bool {
    with(|core| {
        let due = core.switch_due();
        if !due {
            set_alarm(core);
        }
        due
    })
}

pub(crate) fn now() -> u64 {
    // SAFETY: reading the clock has no conditions.
    unsafe { auris_port_now() }
}

pub(crate) fn set_alarm(core: &mut sched::Core) {
    if !core::mem::take(&mut core.alarm_stale) {
        return;
    }
    let next = core.next_alarm();
    if next != core.alarm {
        core.alarm = next;
        // SAFETY: called with the kernel locked, so alarms are set in order.
        unsafe { auris_port_alarm(next) }
    }
}
