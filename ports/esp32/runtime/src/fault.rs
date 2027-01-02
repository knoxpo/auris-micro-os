//! Reports an exception: prints the cause, addresses and registers, then panics with the same
//! message, so that a panic handler can store it.

use core::{
    arch::asm,
    fmt,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{console::Console, interrupt::LINES, pin, watchdog};

use crate::{interrupt, println};

/// The kind for an exception inside a vector. Lower kinds are interrupt levels, where level 1
/// also covers ordinary exceptions.
pub const DOUBLE: u32 = 8;
const LEVEL_1_INTERRUPT: u32 = 4;
/// The kind for breakpoints and watchpoints. The processor treats them as level 6.
const DEBUG: u32 = 6;

/// Filled in by `auris_fault`. The size is a multiple of 16, as the stack below it needs.
#[repr(C, align(16))]
pub struct Fault {
    registers: [u32; 16],
    kind: u32,
    /// The instruction that failed, or that an interrupt came before.
    at: u32,
    /// For [`DOUBLE`]: the code that was running when the first exception came.
    first_at: u32,
    cause: u32,
    /// The data or code address that could not be used, for the causes that have one.
    address: u32,
}

fn describe(cause: u32) -> &'static str {
    match cause {
        0 => "illegal instruction",
        1 => "system call",
        2 | 14 => "cannot run code there",
        3 | 13 | 15 => "wrong kind of memory access",
        6 => "division by zero",
        8 => "privileged instruction",
        9 => "misaligned memory access",
        20 => "code address not allowed",
        28 => "read from an address that is not allowed",
        29 => "write to an address that is not allowed",
        32..=39 => "coprocessor is off",
        _ => "unknown exception",
    }
}

/// The bytes at the end of a stack that nothing may write. A function that skips them by
/// reserving a large array is not noticed.
pub const GUARD: usize = 64;

#[derive(Clone, Copy)]
pub enum Guarded {
    MainStack,
    InterruptStack,
}

/// Makes the processor report every write to the [`GUARD`] bytes at `bottom`. It has two of these
/// watchpoints, and this costs no time.
///
/// # Safety
/// `bottom` must be a multiple of 64, at the lower end of that stack.
pub unsafe fn guard(stack: Guarded, bottom: usize) {
    /// Watches writes, to all 64 bytes.
    const WRITES: u32 = 1 << 31;
    // SAFETY: only this function uses the watchpoints. One that is hit ends in a report.
    unsafe {
        match stack {
            Guarded::MainStack => asm!(
                "wsr.dbreaka0 {0}", "wsr.dbreakc0 {1}", "dsync",
                in(reg) bottom, in(reg) WRITES
            ),
            Guarded::InterruptStack => asm!(
                "wsr.dbreaka1 {0}", "wsr.dbreakc1 {1}", "dsync",
                in(reg) bottom, in(reg) WRITES
            ),
        }
    }
}

fn describe_debug() -> &'static str {
    let cause: u32;
    // SAFETY: only reads a register. It keeps the cause of the last debug exception.
    unsafe { asm!("rsr.debugcause {0}", out(reg) cause) };
    match cause.trailing_zeros() {
        0 => "single step",
        1 => "breakpoint",
        // Which of the two is in bits 8 to 11.
        2 if cause >> 8 & 0xF == Guarded::MainStack as u32 => "main stack overflow",
        2 => "interrupt stack overflow",
        3 | 4 => "break instruction",
        _ => "stopped by a debugger",
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let at = self.at;
        if self.kind == DEBUG {
            return write!(f, "{}, at {at:#010x}", describe_debug());
        }
        if self.kind == 1 && self.cause == LEVEL_1_INTERRUPT || (2..DOUBLE).contains(&self.kind) {
            let level = self.kind;
            write!(
                f,
                "interrupt of level {level} without a handler, at {at:#010x}"
            )?;
            if let Some(lines) = LINES.get(level as usize - 1) {
                let line = (interrupt::pending() & lines).trailing_zeros();
                write!(f, ", line {line}")?;
            }
            return Ok(());
        }
        write!(f, "{} (cause {})", describe(self.cause), self.cause)?;
        if matches!(self.cause, 2 | 3 | 9 | 12..=29) {
            write!(f, ", address {:#010x}", self.address)?;
        }
        write!(f, ", at {at:#010x}")?;
        if self.kind == DOUBLE {
            write!(f, " in a vector, running {:#010x}", self.first_at)?;
        }
        Ok(())
    }
}

static ADDRESS: AtomicU32 = AtomicU32::new(0);

/// For a panic handler: the instruction that an exception came from. None in any other panic.
pub fn fault_address() -> Option<u32> {
    match ADDRESS.load(Relaxed) {
        0 => None,
        at => Some(at),
    }
}

/// `auris_fault` calls this on a stack of its own, with all interrupts masked.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn auris_fault_report(fault: &Fault) -> ! {
    // Not a bool, because the fault may have come from overwritten memory. Volatile, or the
    // compiler would make it one.
    const YES: u32 = 0xFA17_ED00;
    static mut REPORTING: u32 = 0;
    // SAFETY: interrupts are masked and only one core runs, so nothing else is in here.
    let again = unsafe {
        let before = (&raw const REPORTING).read_volatile();
        (&raw mut REPORTING).write_volatile(YES);
        before == YES
    };
    if again {
        // The outputs are off already, or switching them off is what failed.
        // Reporting failed, or the panic handler did. Trying once more would never end.
        println!("\nanother exception during the report");
        Console::flush();
        watchdog::reset();
    }
    // Before the report, because printing takes a while.
    pin::outputs_off();
    watchdog::start(2);
    ADDRESS.store(fault.at, Relaxed);
    println!("\nexception: {fault}\nregisters:");
    for (row, values) in fault.registers.chunks(4).enumerate() {
        let [a, b, c, d] = values else { continue };
        println!("  a{:<2} {a:08x} {b:08x} {c:08x} {d:08x}", row * 4);
    }
    panic!("exception: {fault}");
}
