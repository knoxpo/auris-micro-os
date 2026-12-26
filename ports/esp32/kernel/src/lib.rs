//! The kernel's port to the ESP32, for one core.
//!
//! A thread that does not run always looks the same: the runtime has saved all its registers,
//! including floating point, in a [`Frame`] on its own stack. So there is one way to switch: a
//! software interrupt asks for it, and on the way out the runtime restores the registers of the
//! thread that [`port::on_switch`] returns.
//!
//! Levels 1 to 3 may call the kernel, and critical sections mask them.
#![no_std]
#![cfg(target_arch = "xtensa")]
#![feature(asm_experimental_arch)]

pub mod crash;
pub mod flash;

use core::{arch::asm, ptr};

use auris_chip_esp32::{cpu, interrupt::Source, timer};
use auris_kernel::{IsrCx, port};
use auris_runtime_esp32::interrupt::{self, Frame, Level};

/// Runs an interrupt handler that uses the kernel, then switches if it made that
/// necessary. Every such handler must go through here. `auris_runtime_esp32::interrupt`
/// connects it to its source.
///
/// # Safety
/// Only in an interrupt handler of level 1 to 3.
pub unsafe fn in_interrupt<R>(handler: impl FnOnce(&IsrCx) -> R) -> R {
    // SAFETY: promised by the caller, and the check follows below.
    let result = handler(&unsafe { IsrCx::new() });
    if port::switch_due() {
        interrupt::request_switch();
    }
    result
}

unsafe extern "C" fn switch(saved: *mut Frame) -> *mut Frame {
    #[cfg(feature = "measure")]
    let start = auris_port_cycles();
    static mut STARTED: bool = false;
    // SAFETY: this code cannot interrupt itself, and nothing else uses the variable.
    let started = unsafe { ptr::replace(&raw mut STARTED, true) };
    if let Some(name) = started.then(auris_kernel::stack_check).flatten() {
        panic!("thread {name} has overrun its stack");
    }
    let next = port::on_switch(if started { saved as usize } else { 0 });
    crash::note_thread();
    #[cfg(feature = "measure")]
    measure::switched(start);
    next as *mut Frame
}

fn alarm() {
    timer::clear_alarm();
    if port::on_alarm() {
        interrupt::request_switch();
    }
}

/// How long the kernel keeps interrupts of level 3 and below waiting, in processor cycles.
#[cfg(feature = "measure")]
pub mod measure {
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

    use crate::auris_port_cycles;

    /// By the level that was interrupted, because a section at one level can begin while a
    /// handler of a lower level runs.
    static START: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
    static THREAD: AtomicU32 = AtomicU32::new(0);
    static INTERRUPT: AtomicU32 = AtomicU32::new(0);
    static SWITCH: AtomicU32 = AtomicU32::new(0);

    fn longer(longest: &AtomicU32, start: u32) {
        let time = auris_port_cycles().wrapping_sub(start);
        longest.store(longest.load(Relaxed).max(time), Relaxed);
    }
    // Inside a section of level 3 nothing new is held up, so only lower levels count.
    pub(crate) fn entered(state: usize) {
        if let Some(start) = START.get(state & 0xF) {
            start.store(auris_port_cycles(), Relaxed);
        }
    }
    pub(crate) fn leaving(state: usize) {
        let level = state & 0xF;
        if let Some(start) = START.get(level) {
            let longest = if level == 0 { &THREAD } else { &INTERRUPT };
            longer(longest, start.load(Relaxed));
        }
    }
    pub(crate) fn switched(start: u32) {
        longer(&SWITCH, start);
    }

    /// The longest of each kind.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Longest {
        /// Critical sections that a thread entered.
        pub thread: u32,
        /// Critical sections in interrupt handlers of level 1 and 2.
        pub interrupt: u32,
        /// The part of a thread switch in Rust. Restoring the registers comes on top.
        pub switch: u32,
    }

    impl Longest {
        /// The longer of the two, for each kind.
        pub fn max(self, other: Self) -> Self {
            Self {
                thread: self.thread.max(other.thread),
                interrupt: self.interrupt.max(other.interrupt),
                switch: self.switch.max(other.switch),
            }
        }
    }

    /// Returns the longest since the last call.
    pub fn take_longest() -> Longest {
        Longest {
            thread: THREAD.swap(0, Relaxed),
            interrupt: INTERRUPT.swap(0, Relaxed),
            switch: SWITCH.swap(0, Relaxed),
        }
    }
}

#[unsafe(no_mangle)]
fn auris_port_start() -> ! {
    // SAFETY: nothing may interrupt until the first switch is asked for.
    unsafe { asm!("rsil {0}, 3", out(reg) _) };
    interrupt::connect(Source::TIMER, Level::One, alarm);
    // SAFETY: the kernel returns the frame that it got for a thread last, from here or from
    // `auris_port_first_frame`.
    unsafe { interrupt::set_switch(switch) };
    interrupt::request_switch();
    // SAFETY: allows interrupts. The switch happens at once and never comes back here.
    unsafe { asm!("rsil {0}, 0", out(reg) _) };
    loop {
        core::hint::spin_loop();
    }
}

#[unsafe(no_mangle)]
fn auris_port_first_frame(top: *mut u8, entry: extern "C" fn(usize) -> !, arg: usize) -> usize {
    // SAFETY: the kernel hands over a stack of at least 1024 bytes that ends on a multiple of 16.
    unsafe { interrupt::first_frame(top, entry, arg) as usize }
}

#[unsafe(no_mangle)]
fn auris_port_reschedule() -> bool {
    let state: u32;
    // SAFETY: reads the processor state.
    unsafe { asm!("rsr.ps {0}", out(reg) state) };
    interrupt::request_switch();
    if state & 0xF != 0 {
        return false;
    }
    // The interrupt arrives a few cycles later. A blocked thread must not go on until then.
    while interrupt::switch_requested() {}
    true
}

#[unsafe(no_mangle)]
fn auris_port_enter() -> usize {
    let state: usize;
    // SAFETY: masks levels 1 to 3. As the compiler must assume memory changes here, it
    // moves no access out of the critical section.
    unsafe { asm!("rsil {0}, 3", out(reg) state) };
    #[cfg(feature = "measure")]
    measure::entered(state);
    state
}

#[unsafe(no_mangle)]
fn auris_port_exit(state: usize) {
    #[cfg(feature = "measure")]
    measure::leaving(state);
    // SAFETY: puts back what `auris_port_enter` returned.
    unsafe { asm!("wsr.ps {0}", "rsync", in(reg) state) };
}

#[unsafe(no_mangle)]
fn auris_port_enter_window() -> usize {
    let state: usize;
    // SAFETY: masks levels 1 to 3. Handlers above that belong to this port, and must not
    // use flash.
    unsafe { asm!("rsil {0}, 3", out(reg) state) };
    state
}

#[unsafe(no_mangle)]
fn auris_port_exit_window(state: usize) {
    // SAFETY: puts back what `auris_port_enter_window` returned.
    unsafe { asm!("wsr.ps {0}", "rsync", in(reg) state) };
}

#[unsafe(no_mangle)]
fn auris_port_cycles() -> u32 {
    cpu::cycles()
}

/// Moves the clock forward, to test what happens much later after a reset.
///
/// # Safety
/// Only for tests, and never backwards. Every deadline in between passes at once.
#[cfg(feature = "measure")]
pub unsafe fn set_clock(us: u64) {
    // SAFETY: promised by the caller.
    unsafe { timer::set(us) };
}

#[unsafe(no_mangle)]
fn auris_port_now() -> u64 {
    timer::now()
}

#[unsafe(no_mangle)]
fn auris_port_alarm(at: u64) {
    timer::set_alarm(at);
}

#[unsafe(no_mangle)]
fn auris_port_idle() {
    // SAFETY: waits for any interrupt, with all of them allowed.
    unsafe { asm!("waiti 0") };
}
