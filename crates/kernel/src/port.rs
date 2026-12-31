//! What the kernel needs from a chip. A port defines each of these functions with
//! `#[unsafe(no_mangle)]` and the exact signature below.
//!
//! In return, the port calls [`on_switch`] when it switches and [`on_alarm`] from its
//! timer interrupt.

use crate::{
    sched::{self, Core},
    thread::with,
};

/// How much of a thread's name a port gets.
pub const NAME_LEN: usize = 16;

unsafe extern "Rust" {
    /// Builds the first stack frame of a thread below `top`, so that switching to the
    /// returned stack pointer calls `entry(arg)`. `entry` never returns.
    pub(crate) fn auris_port_first_frame(
        top: *mut u8,
        entry: extern "C" fn(usize) -> !,
        arg: usize,
    ) -> usize;
    /// Keeps the name of the thread with this number for a crash record. Called in a critical
    /// section, before the thread runs. A port that does not need names does nothing.
    pub(crate) fn auris_port_name(thread: usize, name: [u8; NAME_LEN]);
    /// Leaves the boot stack for good and starts the thread that [`on_switch`] returns.
    pub(crate) fn auris_port_start() -> !;
    /// Asks for a switch. In a thread outside a critical section it happens before this
    /// returns, and the result is true. If the thread has masked interrupts, it happens
    /// when they are allowed again, and the result is false. An interrupt handler counts as such
    /// a thread: its own level is masked.
    pub(crate) fn auris_port_reschedule() -> bool;
    /// Masks every interrupt that may call the kernel. Returns the state to restore.
    pub fn auris_port_enter() -> usize;
    pub fn auris_port_exit(state: usize);
    /// Microseconds since reset.
    pub(crate) fn auris_port_now() -> u64;
    /// Calls [`on_alarm`] once at this time, or at once if it has passed. `u64::MAX` means
    /// never, and so may a time that is more than a hundred years away. Replaces the alarm before.
    pub(crate) fn auris_port_alarm(at: u64);
    /// Masks every interrupt whose handler may use flash, and holds back switches, for as long as
    /// a flash operation takes. Returns the state to restore. The clock must go on. Other handlers
    /// may run and call the kernel, if the port keeps the kernel's code in RAM.
    pub(crate) fn auris_port_enter_window() -> usize;
    pub(crate) fn auris_port_exit_window(state: usize);
    /// The fastest counter there is, for traces. It may wrap.
    #[cfg(feature = "trace")]
    pub(crate) fn auris_port_cycles() -> u32;
    /// The number of the highest bit that is set, where the lowest is 0. `bits` is never 0.
    pub(crate) fn auris_port_highest_bit(bits: u32) -> u32;
    /// Waits for the next interrupt.
    pub(crate) fn auris_port_idle();
}

/// Saves the stack pointer of the thread that was running and returns that of the thread
/// to run now. Called by the port with kernel interrupts masked, on a stack that belongs
/// to neither thread or below everything it saved.
///
/// The very first call, when no thread was running, forgets the argument.
pub fn on_switch(old_stack: usize) -> usize {
    with(|core| {
        #[cfg(feature = "times")]
        crate::times::switched(core.current());
        core.switch(old_stack)
    })
}

/// Wakes threads whose deadline has passed. Returns whether a switch is due.
pub fn on_alarm() -> bool {
    let now = now();
    // The port's alarm has gone off, so it has none now.
    let expired = with(|core| {
        core.alarm = u64::MAX;
        core.deadline_passed(now)
    });
    if expired {
        // Several short critical sections, so that urgent interrupts get in between.
        while with(|core| core.expire_some(now)) {}
        with(Core::find_deadline);
    }
    switch_due()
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

/// Microseconds since reset, for code without a context.
pub fn now() -> u64 {
    // SAFETY: reading the clock has no conditions.
    unsafe { auris_port_now() }
}

pub(crate) fn highest_bit(bits: u32) -> u32 {
    // SAFETY: only calculates. The idle thread is always ready, so there is a bit.
    unsafe { auris_port_highest_bit(bits) }
}

pub(crate) fn set_alarm(core: &mut sched::Core) {
    let next = core.next_alarm();
    // Also moves it to a later time. Leaving an early one would save 0.2 us per switch, but its
    // interrupt for nothing would then hit a switch about every 10 ms and make that one 2 us longer.
    if next != core.alarm {
        core.alarm = next;
        // SAFETY: called with the kernel locked, so alarms are set in order.
        unsafe { auris_port_alarm(next) }
    }
}
