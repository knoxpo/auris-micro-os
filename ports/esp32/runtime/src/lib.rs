//! Starts a program on the ESP32, with no Espressif package.
//!
//! The Auris bootloader has already:
//! - stopped the ROM's watchdog in timer group 0, and started the RTC watchdog. About 9
//!   seconds after the bootloader started, that resets the chip unless the program calls
//!   `watchdog::start` or `watchdog::stop`;
//! - copied code and initialised data to RAM, mapped the parts in flash and turned the cache
//!   on for core 0;
//! - left the clocks and the serial port as the ROM set them: 40 MHz and 115200 baud. The
//!   second core is still off.
//!
//! This package then does the rest, in this order: masks all interrupts, sets up the register
//! windows, stack and vectors (`vectors.rs`), clears the zero-initialised data, makes
//! the upper half of the address space raise an exception, runs the processor at 240 MHz, starts
//! the microsecond counter in `auris_chip_esp32::timer`, guards the ends of the main stack and the
//! interrupt stack, refuses chips older than revision 3.0, and calls the function named by
//! [`entry!`]. Null pointers raise one too, but empty addresses between 0x20000000 and
//! 0x80000000 mostly do not: reading them gives a meaningless value.
//! That function gets a processor with no interrupt enabled and floating point ready. Interrupts
//! are not masked: [`interrupt::connect`] is enough to get one.
//!
//! A program needs `-Tauris-runtime.x` in its build script, [`entry!`], and a panic handler,
//! which can be [`on_panic`]. An exception ends in that panic handler too.
//!
//! An interrupt that is enabled without a handler is reported like an exception.
#![no_std]
#![cfg(target_arch = "xtensa")]
#![feature(asm_experimental_arch)]

mod fault;
pub mod interrupt;
mod vectors;

use core::{arch::asm, fmt, panic::PanicInfo};

use auris_chip_esp32::{
    clock::{self, Speed},
    console::Console,
    pin, reset, timer, watchdog,
};
pub use fault::fault_address;
use fault::{GUARD, Guarded};

unsafe extern "C" {
    static mut _bss_start: u32;
    static mut _bss_end: u32;
}

unsafe extern "Rust" {
    /// Defined by `entry!` in the program.
    safe fn auris_main() -> !;
}

/// Names the function that the program starts with: `fn() -> !`.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        fn auris_main() -> ! {
            let main: fn() -> ! = $main;
            main()
        }
    };
}

/// Prints a line on the serial port.
#[macro_export]
macro_rules! println {
    ($($part:tt)*) => { $crate::print(format_args!("{}\n", format_args!($($part)*))) };
}

#[doc(hidden)]
pub fn print(line: fmt::Arguments) {
    let _ = fmt::Write::write_fmt(&mut Console, line);
}

/// The first Rust code. `_start` has set up the processor and the stack.
#[unsafe(no_mangle)]
extern "C" fn auris_start() -> ! {
    // SAFETY: the linker script puts only zero-initialised statics between these two, and
    // none has been used yet.
    unsafe {
        let mut word = &raw mut _bss_start;
        while word < &raw mut _bss_end {
            word.write_volatile(0);
            word = word.add(1);
        }
    }
    forbid_empty_addresses();
    clock::set(Speed::Mhz240);
    timer::start();
    // SAFETY: both stacks end there, and the statics below the main one were cleared above.
    unsafe {
        let main_bottom = (&raw const _bss_end as usize).next_multiple_of(GUARD);
        fault::guard(Guarded::MainStack, main_bottom);
        fault::guard(Guarded::InterruptStack, interrupt::stack_bottom());
    }
    let (major, minor) = reset::revision();
    assert!(
        major >= 3,
        "this program needs chip revision 3.0 or newer, not {major}.{minor}"
    );
    auris_main()
}

const NO_ACCESS: u32 = 15;

/// Makes the processor refuse the upper half of all addresses, where the ESP32 has nothing.
/// The ROM has already done this for the lowest 512 MiB, which covers null pointers.
fn forbid_empty_addresses() {
    // The processor sets access for blocks of 512 MiB. These hold no memory or registers.
    for block in [0x8000_0000u32, 0xA000_0000, 0xC000_0000, 0xE000_0000] {
        // SAFETY: nothing uses these addresses, so taking away access changes nothing else.
        unsafe {
            asm!(
                "wdtlb {access}, {block}",
                "dsync",
                "witlb {access}, {block}",
                "isync",
                access = in(reg) NO_ACCESS,
                block = in(reg) block,
            )
        };
    }
}

/// What a panic handler can do: switches the outputs off, prints the reason and resets the chip.
pub fn on_panic(info: &PanicInfo) -> ! {
    // SAFETY: masks all interrupts, for good.
    unsafe { asm!("rsil {0}, 5", out(reg) _) };
    #[cfg(feature = "second-core")]
    auris_chip_esp32::second_core::take_over();
    pin::outputs_off();
    // In case the message never gets out.
    watchdog::start(2);
    match info.location() {
        Some(at) => println!("\npanic at {}:{}: {}", at.file(), at.line(), info.message()),
        None => println!("\npanic: {}", info.message()),
    }
    Console::flush();
    watchdog::reset()
}

// Here, because the lines above it stay the same then, and so do the messages of a program without it.
#[cfg(feature = "second-core")]
pub mod second_core;
