//! The kernel's port to the ESP32, for one core.
//!
//! A thread that does not run always looks the same: the interrupt entry code has saved
//! all its registers, including floating point, on its own stack. So there is one way to
//! switch. The HAL's `FROM_CPU_INTR0`, at level 1, asks for it, and on the way out the exit code
//! restores the registers of the thread that [`port::on_switch`] returns.
//!
//! Levels 1 to 3 may call the kernel, and critical sections mask them.
#![no_std]
#![cfg(target_arch = "xtensa")]
#![feature(asm_experimental_arch)]

pub mod crash;
pub mod flash;

use core::{arch::asm, cell::UnsafeCell, mem::size_of, ptr};

use auris_chip_esp32::reg;
use auris_kernel::{IsrCx, port};
// Links what `auris-kernel.x` needs. Goes away with roadmap items 0.3 and 1.0.
use esp_bootloader_esp_idf as _;
use esp_hal::{
    interrupt::{self, __rtos_implementation as vectors, InterruptHandler, Priority},
    peripherals::Interrupt,
    system::Cpu,
    trapframe::TrapFrame,
};

/// Timer 0 of timer group 0. The HAL uses other timers of this group.
const TIMER: usize = 0x3FF5_F000;
const CONFIG: usize = TIMER;
const LOW: usize = TIMER + 0x04;
const HIGH: usize = TIMER + 0x08;
const UPDATE: usize = TIMER + 0x0C;
const ALARM_LOW: usize = TIMER + 0x10;
const ALARM_HIGH: usize = TIMER + 0x14;
const LOAD_LOW: usize = TIMER + 0x18;
const LOAD_HIGH: usize = TIMER + 0x1C;
const LOAD: usize = TIMER + 0x20;
const INT_ENABLE: usize = TIMER + 0x98;
const INT_CLEAR: usize = TIMER + 0xA4;

const ENABLED: u32 = 1 << 31;
const COUNT_UP: u32 = 1 << 30;
/// The peripheral clock is 80 MHz, and the timer counts microseconds.
const DIVIDE_BY_80: u32 = 80 << 13;
const LEVEL_INTERRUPT: u32 = 1 << 11;
const ALARM: u32 = 1 << 10;
const RUNNING: u32 = ENABLED | COUNT_UP | DIVIDE_BY_80 | LEVEL_INTERRUPT;

/// `FROM_CPU_INTR0`, through which the HAL asks for a switch. Its handler clears it.
const SWITCH_REQUEST: usize = 0x3FF0_00DC;
const SWITCH_STACK: usize = 3072;

#[repr(C, align(16))]
struct SwitchStack(UnsafeCell<[u8; SWITCH_STACK]>);
// SAFETY: only the switch code uses it, and that cannot interrupt itself.
unsafe impl Sync for SwitchStack {}
static STACK: SwitchStack = SwitchStack(UnsafeCell::new([0; SWITCH_STACK]));

/// Runs an interrupt handler that uses the kernel, then switches if it made that
/// necessary. Every such handler must go through here.
///
/// # Safety
/// Only in an interrupt handler of level 1 to 3.
pub unsafe fn in_interrupt<R>(handler: impl FnOnce(&IsrCx) -> R) -> R {
    // SAFETY: promised by the caller, and the check follows below.
    let result = handler(&unsafe { IsrCx::new() });
    if port::switch_due() {
        vectors::request_context_switch(Cpu::ProCpu);
    }
    result
}

/// `next` is unused: the state of every thread stays on its own stack.
extern "C" fn switch(saved: *mut TrapFrame, _next: *mut TrapFrame) -> *mut TrapFrame {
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
    next as *mut TrapFrame
}

extern "C" fn alarm() {
    // SAFETY: this handler owns the timer's interrupt.
    unsafe { reg::write(INT_CLEAR, 1) };
    if port::on_alarm() {
        vectors::request_context_switch(Cpu::ProCpu);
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
    // SAFETY: this runs once, on the first core, before any thread. The timer is not used
    // by anything else, and the stack is only used for switching.
    unsafe {
        reg::write(CONFIG, 0);
        reg::write(LOAD_LOW, 0);
        reg::write(LOAD_HIGH, 0);
        reg::write(LOAD, 1);
        reg::write(INT_CLEAR, 1);
        reg::write(CONFIG, RUNNING);
        reg::write(INT_ENABLE, reg::read(INT_ENABLE) | 1);
        vectors::set_context_switch_stack(Cpu::ProCpu, STACK.0.get());
        vectors::set_context_switch_handler(Cpu::ProCpu, switch);
    }
    interrupt::bind_handler(
        Interrupt::TG0_T0_LEVEL,
        InterruptHandler::new(alarm, Priority::Priority1),
    );
    vectors::request_context_switch(Cpu::ProCpu);
    // SAFETY: allows interrupts. The switch happens at once and never comes back here.
    unsafe { asm!("rsil {0}, 0", out(reg) _) };
    loop {
        core::hint::spin_loop();
    }
}

#[unsafe(no_mangle)]
fn auris_port_first_frame(top: *mut u8, entry: extern "C" fn(usize) -> !, arg: usize) -> usize {
    /// Room for the registers that a first call may save above the stack pointer.
    const SPILL: usize = 32;
    const FRAME: usize = 256;
    const { assert!(size_of::<TrapFrame>() <= FRAME) };
    const WINDOWED: u32 = 1 << 18;
    const CALLED_BY_CALL4: u32 = 1 << 16;
    const USER_VECTORS: u32 = 1 << 5;
    /// Keeps interrupts out until the very last instruction of the switch clears it, as in
    /// a frame that a real interrupt saved. One in between would lose the return address.
    const IN_EXCEPTION: u32 = 1 << 4;

    let stack = top as usize - SPILL;
    let frame = (stack - FRAME) as *mut TrapFrame;
    // SAFETY: the caller owns the stack, which has at least 1024 bytes. All zeros is a
    // valid frame, because it only has integers.
    unsafe {
        frame.write_bytes(0, 1);
        (*frame).PC = entry as usize as u32;
        (*frame).PS = WINDOWED | CALLED_BY_CALL4 | USER_VECTORS | IN_EXCEPTION;
        (*frame).A1 = stack as u32;
        // The first argument of a function that is called with `call4`.
        (*frame).A6 = arg as u32;
    }
    frame as usize
}

#[unsafe(no_mangle)]
fn auris_port_reschedule() -> bool {
    let state: u32;
    // SAFETY: reads the processor state.
    unsafe { asm!("rsr.ps {0}", out(reg) state) };
    vectors::request_context_switch(Cpu::ProCpu);
    if state & 0xF != 0 {
        return false;
    }
    // The interrupt arrives a few cycles later. A blocked thread must not go on until then.
    // SAFETY: reads the request, which the interrupt clears just before it switches.
    while unsafe { reg::read(SWITCH_REQUEST) } & 1 != 0 {}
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
    let n: u32;
    // SAFETY: reads the cycle counter.
    unsafe { asm!("rsr.ccount {0}", out(reg) n) };
    n
}

/// Moves the clock forward, to test what happens much later after a reset.
///
/// # Safety
/// Only for tests, and never backwards. Every deadline in between passes at once.
#[cfg(feature = "measure")]
pub unsafe fn set_clock(us: u64) {
    let masked = auris_port_enter_window();
    // SAFETY: loads the timer that this port owns.
    unsafe {
        reg::write(LOAD_LOW, us as u32);
        reg::write(LOAD_HIGH, (us >> 32) as u32);
        reg::write(LOAD, 1);
    }
    auris_port_exit_window(masked);
}

#[unsafe(no_mangle)]
fn auris_port_now() -> u64 {
    let masked = auris_port_enter();
    // SAFETY: with interrupts masked, nobody else latches the counter in between.
    let now = unsafe {
        reg::write(UPDATE, 1 << 31);
        while reg::read(UPDATE) & 1 << 31 != 0 {}
        u64::from(reg::read(HIGH)) << 32 | u64::from(reg::read(LOW))
    };
    auris_port_exit(masked);
    now
}

#[unsafe(no_mangle)]
fn auris_port_alarm(at: u64) {
    // SAFETY: the kernel calls this in a critical section. The alarm is off while its two
    // halves do not match. The timer also fires if `at` has already passed.
    unsafe {
        reg::write(CONFIG, RUNNING);
        if at != u64::MAX {
            reg::write(ALARM_LOW, at as u32);
            reg::write(ALARM_HIGH, (at >> 32) as u32);
            reg::write(CONFIG, RUNNING | ALARM);
        }
    }
}

#[unsafe(no_mangle)]
fn auris_port_idle() {
    // SAFETY: waits for any interrupt, with all of them allowed.
    unsafe { asm!("waiti 0") };
}
