//! The kernel's port to the ESP32, for one core.
//!
//! A thread that gives up the processor itself switches at once, inside the call. After an interrupt
//! handler, or if the thread has masked interrupts, a software interrupt asks for the switch. Both
//! end in [`port::on_switch`], and the runtime saves what each of them needs.
//!
//! Levels 1 to 3 may call the kernel, and critical sections mask them.
#![no_std]
#![cfg(target_arch = "xtensa")]
#![feature(asm_experimental_arch, optimize_attribute)]

pub mod adc;
pub mod crash;
pub mod flash;
pub mod i2c;

use core::arch::asm;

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

/// Whether a waiting thread stopped by calling the kernel, and not in an interrupt.
fn by_call(left: usize) -> bool {
    left & 1 != 0
}

unsafe extern "C" fn switch(saved: *mut Frame) -> *mut Frame {
    #[cfg(feature = "measure")]
    let start = auris_port_cycles();
    if let Some(name) = auris_kernel::stack_check() {
        if by_call(saved as usize) {
            // This still runs on the full stack, and a panic needs far more of it. So the thread
            // goes on until interrupts are allowed again, and the one asked for here comes at once
            // then. It ends in the panic below, on its own stack.
            interrupt::request_switch();
            while !interrupt::switch_arrived() {}
            return saved;
        }
        panic!("thread {name} has overrun its stack");
    }
    let next = port::on_switch(saved as usize);
    crash::note_thread();
    #[cfg(feature = "measure")]
    measure::switched(start, saved as usize, next);
    next as *mut Frame
}

/// The linker script puts all kernel code in RAM, so this also runs during a flash window.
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

    use crate::{auris_port_cycles, by_call};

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
    pub(crate) fn switched(start: u32, from: usize, to: usize) {
        longer(&SWITCH, start);
        let kind = if from != to {
            &SWITCHES[usize::from(by_call(from))][usize::from(by_call(to))]
        } else if by_call(from) {
            &IN_VAIN
        } else {
            return;
        };
        kind.fetch_add(1, Relaxed);
    }

    /// Counts switches by whether the old thread called the kernel or was interrupted (1 or 0), and
    /// then the same for the new thread. One that has not run yet counts as interrupted.
    pub static SWITCHES: [[AtomicU32; 2]; 2] = [const { [const { AtomicU32::new(0) }; 2] }; 2];
    /// Calls that had to switch, but then found that the thread may go on. That happens when an
    /// interrupt has switched just before.
    pub static IN_VAIN: AtomicU32 = AtomicU32::new(0);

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
    // For a program that never calls `collect`.
    crash::forget_last();
    // SAFETY: nothing may interrupt until the first switch is asked for.
    unsafe { asm!("rsil {0}, 3", out(reg) _) };
    interrupt::connect(Source::TIMER, Level::One, alarm);
    // SAFETY: the kernel returns the frame that it got for a thread last, from here or from
    // `auris_port_first_frame`.
    unsafe { interrupt::set_switch(switch) };
    // SAFETY: level 1 to 3 are masked, and the switch function is set.
    unsafe { interrupt::switch_now() };
    unreachable!("the kernel does not know this code as a thread");
}

#[unsafe(no_mangle)]
fn auris_port_first_frame(top: *mut u8, entry: extern "C" fn(usize) -> !, arg: usize) -> usize {
    // SAFETY: the kernel hands over a stack of at least 1024 bytes that ends on a multiple of 16.
    unsafe { interrupt::first_frame(top, entry, arg) as usize }
}

#[unsafe(no_mangle)]
fn auris_port_reschedule() -> bool {
    let state: u32;
    // SAFETY: masks levels 1 to 3.
    unsafe { asm!("rsil {0}, 3", out(reg) state) };
    let now = state & 0xF == 0;
    if now {
        // SAFETY: nothing was masked, so this is a thread: the runtime runs every interrupt handler
        // with its own level masked. Now levels 1 to 3 are masked, and the kernel has started.
        unsafe { interrupt::switch_now() };
    } else {
        interrupt::request_switch();
    }
    // SAFETY: puts the state back.
    unsafe { asm!("wsr.ps {0}", "rsync", in(reg) state) };
    now
}

#[unsafe(no_mangle)]
fn auris_port_enter() -> usize {
    #[cfg(feature = "second-core")]
    auris_chip_esp32::second_core::only_core_0();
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
    // Handlers in RAM go on, also `alarm`. A switch waits until the window ends.
    let held = interrupt::hold_flash_handlers() as usize;
    // Only now, so that no other thread can let core 1 go on before this window ends.
    #[cfg(feature = "second-core")]
    auris_chip_esp32::second_core::park();
    held
}

#[unsafe(no_mangle)]
fn auris_port_exit_window(state: usize) {
    #[cfg(feature = "second-core")]
    auris_chip_esp32::second_core::unpark();
    interrupt::release_flash_handlers(state as u32);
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
    // The emulator loses an alarm that the clock jumps over. The kernel then sets the right one.
    timer::set_alarm(us);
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
fn auris_port_highest_bit(bits: u32) -> u32 {
    let zeros: u32;
    // SAFETY: counts the zeros above the bit. The compiler does not know this instruction and would
    // take about 35 others.
    unsafe { asm!("nsau {0}, {1}", out(reg) zeros, in(reg) bits, options(pure, nomem, nostack)) };
    31 - zeros
}

#[unsafe(no_mangle)]
fn auris_port_idle() {
    #[cfg(feature = "light-sleep")]
    if idle::instead() {
        return;
    }
    // SAFETY: waits for any interrupt, with all of them allowed.
    unsafe { asm!("waiti 0") };
}

// From here on at the end, because messages of a panic hold line numbers. So a program without these
// modules stays the same to the byte.
#[cfg(feature = "sleep")]
pub mod awake;
#[cfg(feature = "light-sleep")]
pub mod idle;
#[cfg(feature = "light-sleep")]
pub mod levels;
pub mod one_wire;
pub mod pulse;
pub mod rmt;
#[cfg(feature = "second-core")]
pub mod second_core;
pub mod spi;
pub mod uart;

/// Whether the time is over. For a wait that looks at the hardware once more before it gives up.
fn is_over(cx: &auris_kernel::ThreadCx, deadline: auris_kernel::Deadline) -> bool {
    deadline <= auris_kernel::Deadline::at(cx.now())
}
