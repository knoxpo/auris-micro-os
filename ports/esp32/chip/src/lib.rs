//! ESP32 facts and register code that the bootloader and programs share: flash layout,
//! program format, serial output, watchdog, revision and reset reason. For programs also: clock,
//! timer, interrupt matrix, serial input, pins, I2C, ADC, factory data in the fuses, random
//! numbers, and the radio's power and clocks.
//! Uses no Espressif library, only the functions in the chip's own ROM.
#![no_std]
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

use auris_boot::{Layout, Region};
use layout::FlashLayout;

pub mod adc;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
mod block;
pub mod efuse;
pub mod i2c;
pub mod image;
pub mod interrupt;
pub mod layout;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
pub mod one_wire;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
pub mod peripheral;
pub mod pin;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
pub mod pulse;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
pub mod pwm;
pub mod random;
pub mod reset;
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
pub mod rmt;
pub mod sleep;
pub mod spi;
pub mod uart;

#[cfg(target_arch = "xtensa")]
pub mod clock;
#[cfg(target_arch = "xtensa")]
pub mod console;
#[cfg(target_arch = "xtensa")]
pub mod cpu;
// The computer has it for tests of its rules.
#[cfg(any(not(target_arch = "xtensa"), feature = "cut-points"))]
pub mod cut_points;
#[cfg(all(target_arch = "xtensa", not(feature = "cut-points")))]
pub mod flash;
#[cfg(target_arch = "xtensa")]
pub mod radio;
#[cfg(all(target_arch = "xtensa", feature = "second-core"))]
pub mod second_core;
#[cfg(target_arch = "xtensa")]
pub mod second_timer;
#[cfg(all(target_arch = "xtensa", not(feature = "cut-points")))]
pub mod serial;
#[cfg(all(target_arch = "xtensa", feature = "signed-start"))]
pub mod signed_start;
#[cfg(target_arch = "xtensa")]
pub mod timer;
#[cfg(any(test, all(target_arch = "xtensa", feature = "second-core")))]
mod two_cores;
#[cfg(all(target_arch = "xtensa", not(feature = "cut-points")))]
pub mod watchdog;
#[cfg(target_arch = "xtensa")]
pub mod wiring;

#[cfg(any(
    all(feature = "nano", feature = "lite-512k"),
    all(feature = "nano", feature = "lite-1m"),
    all(feature = "lite-512k", feature = "lite-1m"),
))]
compile_error!(
    "`auris build` chooses nano, lite-512k or lite-1m, so leave all of them out of Cargo.toml"
);

#[cfg(all(target_arch = "xtensa", feature = "cut-points"))]
pub use cut_points::hooked::{flash, serial, watchdog};
#[cfg(all(feature = "cut-points", feature = "signed-start"))]
compile_error!("the tests with cut-points have no signed start");
#[cfg(all(feature = "cut-points", feature = "sleep"))]
compile_error!("the tests with cut-points have no sleep");
#[cfg(all(feature = "cut-points", feature = "second-core"))]
compile_error!("the tests with cut-points have no second core");

/// The layout that this bootloader or program is built for.
pub const FLASH: FlashLayout = if cfg!(feature = "nano") {
    layout::NANO
} else if cfg!(feature = "lite-512k") {
    layout::LITE_512K
} else if cfg!(feature = "lite-1m") {
    layout::LITE_1M
} else {
    layout::MICRO
};

// Short names for its parts.
pub const LAYOUT: Layout = FLASH.boot;
pub const BOOTLOADER: Region = FLASH.bootloader;
/// Settings, and pairing keys where there is room for them.
pub const SETTINGS: Region = FLASH.settings;
pub const CRASH_AND_LOGS: Region = FLASH.crash_and_logs;
/// What a test may erase. Any other program must not.
pub const TEST_SECTOR: Region = FLASH.test_sector();

#[cfg(target_arch = "xtensa")]
pub mod reg {
    /// # Safety
    /// `address` must be a register that may be read now.
    #[inline(always)]
    #[cfg_attr(feature = "second-core", track_caller)]
    pub unsafe fn read(address: usize) -> u32 {
        #[cfg(feature = "second-core")]
        crate::second_core::check_register(address);
        // SAFETY: promised by the caller.
        unsafe { (address as *const u32).read_volatile() }
    }

    /// # Safety
    /// `address` must be a register, and `value` must be valid for it now.
    #[inline(always)]
    #[cfg_attr(feature = "second-core", track_caller)]
    pub unsafe fn write(address: usize, value: u32) {
        #[cfg(feature = "second-core")]
        crate::second_core::check_register(address);
        // SAFETY: promised by the caller.
        unsafe { (address as *mut u32).write_volatile(value) }
    }
}

/// Whether core 1 runs a function of the program. The chip must not sleep then: the function has no way to
/// say that it is done, and light sleep would stop it in the middle.
// At the end, because messages of a panic hold line numbers.
#[cfg(target_arch = "xtensa")]
#[inline(always)]
pub fn second_core_runs() -> bool {
    #[cfg(feature = "second-core")]
    return second_core::is_released();
    #[cfg(not(feature = "second-core"))]
    false
}
