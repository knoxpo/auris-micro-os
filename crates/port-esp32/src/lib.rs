//! The ESP32 port: flash layout, program format and direct register access.
//! Uses no Espressif library, only the functions in the chip's own ROM.
#![no_std]

use auris_boot::Layout;

pub mod image;

#[cfg(target_arch = "xtensa")]
pub mod console;
#[cfg(target_arch = "xtensa")]
pub mod flash;
#[cfg(target_arch = "xtensa")]
pub mod watchdog;

/// Marks images built for this chip.
pub const TARGET: u32 = u32::from_le_bytes(*b"ES32");

/// PRD 5.1. Slots start on a 64 KiB boundary because the flash cache maps whole pages.
pub const LAYOUT: Layout = Layout {
    selection: [0x1_0000, 0x1_1000],
    slots: [0x2_0000, 0x10_0000],
    slot_size: 0xE_0000,
    sector_size: 0x1000,
    target: TARGET,
};

#[cfg(target_arch = "xtensa")]
pub(crate) mod reg {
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
