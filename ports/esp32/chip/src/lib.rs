//! ESP32 facts and register code that the bootloader and programs share: flash layout,
//! program format, serial output, watchdog, revision and reset reason. For programs also: clock,
//! timer, interrupt matrix, serial input, pins, I2C, ADC, factory data in the fuses and random
//! numbers.
//! Uses no Espressif library, only the functions in the chip's own ROM.
#![no_std]
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

use auris_boot::{Layout, Region};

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

// The other parts of flash, each in whole sectors. What is in no region is reserved.

/// The program that the ROM starts, and later its signature.
pub const BOOTLOADER: Region = Region::new(0x1000, 0xE000);
/// Kept free for a partition table, which Auris does not use.
pub const PARTITION_TABLE: Region = Region::new(0xE000, 0xF000);
pub const RADIO_CALIBRATION: Region = Region::new(0x1_2000, 0x1_3000);
/// Serial number, label code secret, board revision and calibration.
pub const FACTORY_DATA: Region = Region::new(0x1_3000, 0x1_7000);
/// How far an update has come. Two sectors, so that one can be erased while the other is valid.
pub const UPDATE_PROGRESS: Region = Region::new(0x1_7000, 0x1_9000);
/// Reserved flash. The tests on the ESP32 use this sector, and a program must not.
pub const TEST_SECTOR: Region = Region::new(0x1_9000, 0x1_A000);
/// Settings and pairing keys.
pub const SETTINGS: Region = Region::new(0x1E_0000, 0x1F_0000);
/// Crash records use all of it today.
pub const CRASH_AND_LOGS: Region = Region::new(0x1F_0000, 0x20_0000);

#[cfg(test)]
mod tests {
    use super::*;
    use auris_boot::Slot;
    use std::vec::Vec;

    #[test]
    fn the_parts_of_flash_do_not_overlap() {
        let mut regions = Vec::from([
            BOOTLOADER,
            PARTITION_TABLE,
            RADIO_CALIBRATION,
            FACTORY_DATA,
            UPDATE_PROGRESS,
            TEST_SECTOR,
            SETTINGS,
            CRASH_AND_LOGS,
        ]);
        regions.extend(LAYOUT.selection.map(|at| Region::new(at, at + 0x1000)));
        regions.extend(Slot::ALL.map(|slot| LAYOUT.slot_region(slot)));
        regions.sort_by_key(|region| region.start);
        for region in &regions {
            assert_eq!(region.start % LAYOUT.sector_size, 0, "{region:x?}");
            assert_eq!(region.end % LAYOUT.sector_size, 0, "{region:x?}");
        }
        for pair in regions.windows(2) {
            assert!(pair[0].end <= pair[1].start, "{pair:x?}");
        }
        assert_eq!(regions.last().unwrap().end, 2 * 1024 * 1024);
    }
}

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
