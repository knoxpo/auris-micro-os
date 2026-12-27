//! Where everything is in flash, for each profile that works, and the largest program and
//! bootloader. Nothing else names an address: the bootloader, programs and the tools take it from here.
//!
//! A bootloader or program is built for one of these layouts. The feature of this package with the
//! name of the layout chooses it, and without one it is `micro`. Cargo keeps builds with different
//! features apart, so two layouts can share one target folder.

use auris_boot::{Layout, Region};

const SECTOR: u32 = 0x1000;
const KIB: u32 = 1024;

#[derive(Clone, Copy, Debug)]
pub struct FlashLayout {
    /// Also the feature that chooses it, except for `micro`.
    pub name: &'static str,
    /// What the profile may use, from the start of flash. Nothing here is outside of it.
    pub size: u32,
    /// How large the bootloader says that the flash is. The ROM and the driver refuse
    /// everything beyond, also if the chip has more.
    pub visible: u32,
    /// The program that the ROM starts, and in its last sector later its signature.
    pub bootloader: Region,
    /// Slots and slot choice. Its target marks the images of this layout, so that no bootloader
    /// starts a program that would look for crash records or slots in other places.
    pub boot: Layout,
    /// The largest program that a build allows, without its record.
    pub program_limit: u32,
    /// Only for profiles with a radio.
    pub radio_calibration: Option<Region>,
    /// Serial number, label code secret, board revision and calibration.
    pub factory_data: Region,
    /// How far an update has come. Two sectors, so that one can be erased while the other is valid.
    pub update_progress: Region,
    /// Settings and pairing keys.
    pub settings: Region,
    /// Crash records use all of it today.
    pub crash_and_logs: Region,
}

pub const ALL: [FlashLayout; 3] = [LITE_512K, LITE_1M, MICRO];

/// The first sector stays free. 0xE000 to 0x10000 and 0x19000 to 0x20000 are reserved.
pub const MICRO: FlashLayout = FlashLayout {
    name: "micro",
    size: 2048 * KIB,
    // More than the profile uses. It was so before there were other profiles.
    visible: 4096 * KIB,
    bootloader: Region::new(0x1000, 0xE000),
    boot: Layout {
        selection: [0x1_0000, 0x1_1000],
        slots: [0x2_0000, 0x10_0000],
        slot_size: 0xE_0000,
        sector_size: SECTOR,
        target: u32::from_le_bytes(*b"ES32"),
    },
    // A slot could hold more, but the rest is reserved for growth.
    program_limit: 704 * KIB,
    radio_calibration: Some(Region::new(0x1_2000, 0x1_3000)),
    factory_data: Region::new(0x1_3000, 0x1_7000),
    update_progress: Region::new(0x1_7000, 0x1_9000),
    settings: Region::new(0x1E_0000, 0x1F_0000),
    crash_and_logs: Region::new(0x1F_0000, 0x20_0000),
};

pub const LITE_1M: FlashLayout = lite("lite-1m", 1024 * KIB, *b"EL1M");
pub const LITE_512K: FlashLayout = lite("lite-512k", 512 * KIB, *b"EL5K");

/// 64 KiB for the bootloader and the slot choice, two slots as large as possible, and 64 KiB
/// for data. Slots start on a 64 KiB boundary because the flash cache maps whole pages.
const fn lite(name: &'static str, size: u32, target: [u8; 4]) -> FlashLayout {
    let first = 0x1_0000;
    let data = size - 0x1_0000;
    let slot_size = (data - first) / 2;
    FlashLayout {
        name,
        size,
        visible: size,
        bootloader: Region::new(0x1000, 0xE000),
        boot: Layout {
            selection: [0xE000, 0xF000],
            slots: [first, first + slot_size],
            slot_size,
            sector_size: SECTOR,
            target: u32::from_le_bytes(target),
        },
        program_limit: slot_size - SECTOR,
        radio_calibration: None,
        settings: Region::new(data, data + 0x8000),
        crash_and_logs: Region::new(data + 0x8000, data + 0xC000),
        update_progress: Region::new(data + 0xC000, data + 0xE000),
        factory_data: Region::new(data + 0xE000, size),
    }
}

impl FlashLayout {
    pub fn named(name: &str) -> Option<&'static Self> {
        const { &ALL }.iter().find(|layout| layout.name == name)
    }

    /// The last sector of its part is for the signature.
    pub const fn bootloader_limit(&self) -> u32 {
        self.bootloader.size() - self.boot.sector_size
    }

    /// Both sectors that say which slot to start.
    pub const fn slot_choice(&self) -> Region {
        Region::new(
            self.boot.selection[0],
            self.boot.selection[1] + self.boot.sector_size,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use auris_boot::Slot;

    use super::*;

    fn parts(layout: &FlashLayout) -> Vec<Region> {
        let mut parts = Vec::from([
            layout.bootloader,
            layout.slot_choice(),
            layout.boot.slot_region(Slot::A),
            layout.boot.slot_region(Slot::B),
            layout.factory_data,
            layout.update_progress,
            layout.settings,
            layout.crash_and_logs,
        ]);
        parts.extend(layout.radio_calibration);
        parts.sort_by_key(|part| part.start);
        parts
    }

    #[test]
    fn the_parts_do_not_overlap_and_end_with_the_profile() {
        for layout in &ALL {
            let parts = parts(layout);
            for part in &parts {
                assert_eq!(part.start % SECTOR, 0, "{} {part:x?}", layout.name);
                assert_eq!(part.end % SECTOR, 0, "{} {part:x?}", layout.name);
            }
            for pair in parts.windows(2) {
                assert!(pair[0].end <= pair[1].start, "{} {pair:x?}", layout.name);
            }
            // The ROM looks for the bootloader there.
            assert_eq!(parts[0].start, 0x1000);
            assert_eq!(parts.last().unwrap().end, layout.size, "{}", layout.name);
            assert!(layout.size <= layout.visible);
        }
    }

    #[test]
    fn slots_start_with_a_page_and_hold_the_largest_program() {
        for layout in &ALL {
            for slot in layout.boot.slots {
                assert_eq!(slot % crate::image::PAGE, 0, "{}", layout.name);
            }
            assert!(layout.program_limit <= layout.boot.max_image());
            assert_eq!(layout.program_limit % 4, 0);
            assert_eq!(layout.bootloader_limit(), 48 * KIB);
            assert_eq!(
                layout.boot.selection[1],
                layout.boot.selection[0] + layout.boot.sector_size
            );
        }
    }

    /// Two sectors are the least that an update and one bank pair of settings need. Four hold
    /// what `crash-test` leaves.
    #[test]
    fn lite_has_room_for_everything_that_lasts() {
        for layout in [LITE_512K, LITE_1M] {
            assert_eq!(layout.settings.size(), 8 * SECTOR);
            assert_eq!(layout.crash_and_logs.size(), 4 * SECTOR);
            assert_eq!(layout.update_progress.size(), 2 * SECTOR);
            assert_eq!(layout.factory_data.size(), 2 * SECTOR);
            // No gap from the slot choice on.
            for pair in parts(&layout)[1..].windows(2) {
                assert_eq!(pair[0].end, pair[1].start, "{} {pair:x?}", layout.name);
            }
        }
    }

    /// The numbers of proposals/nano-and-lite.md, and for Micro those that it always had. A part
    /// that moves is lost on every device that has it already.
    #[test]
    fn the_layouts_are_the_agreed_ones() {
        // Slot choice, both slots, settings, crash records, update progress, factory data.
        for (layout, largest_kib, starts) in [
            (
                LITE_512K,
                188,
                [
                    0xE000, 0x1_0000, 0x4_0000, 0x7_0000, 0x7_8000, 0x7_C000, 0x7_E000,
                ],
            ),
            (
                LITE_1M,
                444,
                [
                    0xE000, 0x1_0000, 0x8_0000, 0xF_0000, 0xF_8000, 0xF_C000, 0xF_E000,
                ],
            ),
            (
                MICRO,
                704,
                [
                    0x1_0000, 0x2_0000, 0x10_0000, 0x1E_0000, 0x1F_0000, 0x1_7000, 0x1_3000,
                ],
            ),
        ] {
            let found = [
                layout.slot_choice().start,
                layout.boot.slots[0],
                layout.boot.slots[1],
                layout.settings.start,
                layout.crash_and_logs.start,
                layout.update_progress.start,
                layout.factory_data.start,
            ];
            assert_eq!(found, starts, "{}", layout.name);
            assert_eq!(layout.program_limit, largest_kib * KIB);
        }
    }

    /// Otherwise a bootloader could start a program that uses flash in another way.
    #[test]
    fn every_layout_has_its_own_name_and_mark() {
        for (i, layout) in ALL.iter().enumerate() {
            for other in &ALL[i + 1..] {
                assert_ne!(layout.name, other.name);
                assert_ne!(layout.boot.target, other.boot.target);
            }
            assert_eq!(FlashLayout::named(layout.name).unwrap().size, layout.size);
        }
        assert!(FlashLayout::named("nano").is_none());
    }
}
