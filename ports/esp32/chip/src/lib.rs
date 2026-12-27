//! ESP32 facts and register code that the bootloader and programs share: flash layout,
//! program format, serial output, watchdog, revision and reset reason. For programs also: clock,
//! timer, interrupt matrix, serial input, pins, I2C, ADC, factory data in the fuses and random
//! numbers.
//! Uses no Espressif library, only the functions in the chip's own ROM.
#![no_std]
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

use auris_boot::Layout;

pub mod adc;
pub mod efuse;
pub mod i2c;
pub mod image;
pub mod interrupt;
pub mod pin;
pub mod random;
pub mod reset;

#[cfg(target_arch = "xtensa")]
pub mod clock;
#[cfg(target_arch = "xtensa")]
pub mod console;
#[cfg(target_arch = "xtensa")]
pub mod cpu;
#[cfg(target_arch = "xtensa")]
pub mod flash;
#[cfg(target_arch = "xtensa")]
pub mod second_timer;
#[cfg(target_arch = "xtensa")]
pub mod serial;
#[cfg(target_arch = "xtensa")]
pub mod timer;
#[cfg(target_arch = "xtensa")]
pub mod watchdog;
#[cfg(target_arch = "xtensa")]
pub mod wiring;

/// Marks images built for this chip.
pub const TARGET: u32 = u32::from_le_bytes(*b"ES32");

/// Slots start on a 64 KiB boundary because the flash cache maps whole pages.
pub const LAYOUT: Layout = Layout {
    selection: [0x1_0000, 0x1_1000],
    slots: [0x2_0000, 0x10_0000],
    slot_size: 0xE_0000,
    sector_size: 0x1000,
    target: TARGET,
};

/// Where an update saves its progress: nine sectors that nothing else uses.
pub const UPDATE_PROGRESS: core::ops::Range<u32> = 0x1_7000..0x2_0000;

#[cfg(target_arch = "xtensa")]
pub mod reg {
    /// # Safety
    /// `address` must be a register that may be read now.
    #[inline(always)]
    pub unsafe fn read(address: usize) -> u32 {
        // SAFETY: promised by the caller.
        unsafe { (address as *const u32).read_volatile() }
    }

    /// # Safety
    /// `address` must be a register, and `value` must be valid for it now.
    #[inline(always)]
    pub unsafe fn write(address: usize, value: u32) {
        // SAFETY: promised by the caller.
        unsafe { (address as *mut u32).write_volatile(value) }
    }
}
