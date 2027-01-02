//! Where everything is in flash, for each profile that works, and the largest program and
//! bootloader. Nothing else names an address: the bootloader, programs and the tools take it from here.
//!
//! A bootloader or program is built for one of these layouts. The feature of this package with the
//! name of the layout chooses it, and without one it is `micro`. Cargo keeps builds with different
//! features apart, so two layouts can share one target folder.

use auris_boot::{Layout, Region, SlotB};

const SECTOR: u32 = 0x1000;
const KIB: u32 = 1024;

#[derive(Clone, Copy, Debug)]
pub struct FlashLayout {
    /// Also the feature that chooses it, except for `micro`.
    pub name: &'static str,
    /// What the profile may use, from the start of flash. Nothing here is outside of it, except for
    /// `volumes`.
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
    /// Only for profiles with two slots.
    pub update_progress: Option<Region>,
    /// Settings, and pairing keys where there is room for them.
    pub settings: Region,
    /// Crash records use all of it today.
    pub crash_and_logs: Region,
    /// Volumes for files and raw data of the program, behind everything else. Only a chip that has
    /// more flash than the profile needs has it, so ask the chip first: see [`chip_size`]. Without it,
    /// there are only volumes in RAM.
    pub volumes: Option<Region>,
    /// Reserved flash that only the tests on the ESP32 use. Lite and Nano have none to spare.
    pub spare_test_sector: Option<Region>,
}

pub const ALL: [FlashLayout; 4] = [NANO, LITE_512K, LITE_1M, MICRO];

/// The first sector stays free. 0xE000 to 0x10000 and 0x19000 to 0x20000 are reserved, and the
/// tests use the first sector of the second part.
pub const MICRO: FlashLayout = FlashLayout {
    name: "micro",
    size: 2048 * KIB,
    // More than the 2 MiB of the profile, for the volumes on chips that have it.
    visible: 4096 * KIB,
    bootloader: Region::new(0x1000, 0xE000),
    boot: Layout {
        slot_a: 0x2_0000,
        slot_b: Some(SlotB {
            start: 0x10_0000,
            selection: [0x1_0000, 0x1_1000],
        }),
        slot_size: 0xE_0000,
        sector_size: SECTOR,
        target: u32::from_le_bytes(*b"ES32"),
    },
    // A slot could hold more, but the rest is reserved for growth.
    program_limit: 704 * KIB,
    radio_calibration: Some(Region::new(0x1_2000, 0x1_3000)),
    factory_data: Region::new(0x1_3000, 0x1_7000),
    update_progress: Some(Region::new(0x1_7000, 0x1_9000)),
    settings: Region::new(0x1E_0000, 0x1F_0000),
    crash_and_logs: Region::new(0x1F_0000, 0x20_0000),
    volumes: Some(Region::new(0x20_0000, 0x40_0000)),
    spare_test_sector: Some(Region::new(0x1_9000, 0x1_A000)),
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
            slot_a: first,
            slot_b: Some(SlotB {
                start: first + slot_size,
                selection: [0xE000, 0xF000],
            }),
            slot_size,
            sector_size: SECTOR,
            target: u32::from_le_bytes(target),
        },
        program_limit: slot_size - SECTOR,
        radio_calibration: None,
        settings: Region::new(data, data + 0x8000),
        crash_and_logs: Region::new(data + 0x8000, data + 0xC000),
        update_progress: Some(Region::new(data + 0xC000, data + 0xE000)),
        factory_data: Region::new(data + 0xE000, size),
        volumes: None,
        spare_test_sector: None,
    }
}

/// One slot, so there is no trial and no way back. It takes everything behind the first 64 KiB,
/// and the bootloader shares those with two sectors each for what lasts.
pub const NANO: FlashLayout = FlashLayout {
    name: "nano",
    size: 256 * KIB,
    visible: 256 * KIB,
    bootloader: Region::new(0x1000, 0xA000),
    boot: Layout {
        slot_a: 0x1_0000,
        slot_b: None,
        slot_size: 0x3_0000,
        sector_size: SECTOR,
        target: u32::from_le_bytes(*b"EN25"),
    },
    program_limit: 0x3_0000 - SECTOR,
    radio_calibration: None,
    settings: Region::new(0xA000, 0xC000),
    crash_and_logs: Region::new(0xC000, 0xE000),
    update_progress: None,
    factory_data: Region::new(0xE000, 0x1_0000),
    volumes: None,
    spare_test_sector: None,
};

impl FlashLayout {
    pub fn named(name: &str) -> Option<&'static Self> {
        const { &ALL }.iter().find(|layout| layout.name == name)
    }

    /// The last sector of its part is for the signature.
    pub const fn bootloader_limit(&self) -> u32 {
        self.bootloader.size() - self.boot.sector_size
    }

    /// What a test may erase: the reserved sector, or without one the first of the settings.
    pub const fn test_sector(&self) -> Region {
        match self.spare_test_sector {
            Some(sector) => sector,
            None => Region::new(
                self.settings.start,
                self.settings.start + self.boot.sector_size,
            ),
        }
    }

    /// Both sectors that say which slot to start.
    pub const fn slot_choice(&self) -> Option<Region> {
        match self.boot.slot_b {
            Some(SlotB {
                selection: [first, second],
                ..
            }) => Some(Region::new(first, second + self.boot.sector_size)),
            None => None,
        }
    }
}

/// How large a flash chip is. `id` is what it answers to the command `RDID`: maker, type and size,
/// the maker in the lowest byte. None if that is no size that we know.
///
/// Addresses behind the end of a chip begin at its start again. So writing to a volume on a chip that
/// is too small would overwrite the bootloader.
pub const fn chip_size(id: u32) -> Option<u32> {
    match id >> 16 & 0xFF {
        // As a power of two, from 256 KiB to 16 MiB. More has other commands.
        bits @ 18..=24 => Some(1 << bits),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use auris_boot::Slot;

    use super::*;

    /// The parts of the system: everything except for the volumes.
    fn parts(layout: &FlashLayout) -> Vec<Region> {
        let mut parts = Vec::from([
            layout.bootloader,
            layout.factory_data,
            layout.settings,
            layout.crash_and_logs,
        ]);
        parts.extend(
            layout
                .boot
                .slots()
                .iter()
                .map(|s| layout.boot.slot_region(*s)),
        );
        parts.extend(layout.slot_choice());
        parts.extend(layout.update_progress);
        parts.extend(layout.radio_calibration);
        parts.extend(layout.spare_test_sector);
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
            // Behind that, there are only volumes, and nobody can reach anything behind those.
            let end = layout.volumes.map_or(layout.size, |volumes| {
                assert_eq!(volumes.start, layout.size, "{}", layout.name);
                volumes.end
            });
            assert_eq!(layout.visible, end, "{}", layout.name);
        }
    }

    /// So the disk for volumes, which is exactly this region, holds no part of the system.
    #[test]
    fn volumes_are_only_in_micro_and_apart_from_the_system() {
        for layout in &ALL {
            let Some(volumes) = layout.volumes else {
                assert_ne!(layout.name, "micro");
                continue;
            };
            assert_eq!(layout.name, "micro");
            assert_eq!((volumes.start % SECTOR, volumes.end % SECTOR), (0, 0));
            // The most that one volume of `auris-fs` can have.
            assert_eq!(volumes.size(), 512 * SECTOR);
            for part in parts(layout) {
                assert!(part.end <= volumes.start, "{part:x?}");
            }
        }
    }

    #[test]
    fn a_chip_says_how_large_it_is() {
        // Chips of three makers, with 4, 2 and 16 MiB.
        assert_eq!(chip_size(0x16_40C8), Some(MICRO.volumes.unwrap().end));
        assert_eq!(chip_size(0x15_40EF), Some(MICRO.size));
        assert_eq!(chip_size(0x18_4020), Some(16 << 20));
        // No answer, and sizes that need other commands.
        for id in [0, 0xFF_FFFF, 0x19_40EF, 0x20_4020] {
            assert_eq!(chip_size(id), None);
        }
    }

    #[test]
    fn slots_start_with_a_page_and_hold_the_largest_program() {
        for layout in &ALL {
            for &slot in layout.boot.slots() {
                assert_eq!(
                    layout.boot.slot(slot) % crate::image::PAGE,
                    0,
                    "{}",
                    layout.name
                );
            }
            assert!(layout.program_limit <= layout.boot.max_image());
            assert_eq!(layout.program_limit % 4, 0);
            let limit = if layout.name == "nano" { 32 } else { 48 };
            assert_eq!(layout.bootloader_limit(), limit * KIB);
            if let Some(SlotB { selection, .. }) = layout.boot.slot_b {
                assert_eq!(selection[1], selection[0] + layout.boot.sector_size);
            }
        }
    }

    /// Two sectors are the least that an update and one bank pair of settings need. Four hold
    /// what `crash-test` leaves.
    #[test]
    fn lite_has_room_for_everything_that_lasts() {
        for layout in [LITE_512K, LITE_1M] {
            assert_eq!(layout.settings.size(), 8 * SECTOR);
            assert_eq!(layout.crash_and_logs.size(), 4 * SECTOR);
            assert_eq!(layout.update_progress.unwrap().size(), 2 * SECTOR);
            assert_eq!(layout.factory_data.size(), 2 * SECTOR);
            // No gap from the slot choice on.
            for pair in parts(&layout)[1..].windows(2) {
                assert_eq!(pair[0].end, pair[1].start, "{} {pair:x?}", layout.name);
            }
        }
    }

    /// Two sectors are the least for each: while one is erased, the other still counts.
    #[test]
    fn nano_has_one_slot_and_two_sectors_for_each_part() {
        assert_eq!(NANO.boot.slots(), [Slot::A]);
        assert_eq!((NANO.slot_choice(), NANO.update_progress), (None, None));
        for part in [NANO.settings, NANO.crash_and_logs, NANO.factory_data] {
            assert_eq!(part.size(), 2 * SECTOR);
        }
        for pair in parts(&NANO).windows(2) {
            assert_eq!(pair[0].end, pair[1].start, "{pair:x?}");
        }
    }

    /// The numbers of proposals/nano-and-lite.md, and for Micro those that it always had. A part
    /// that moves is lost on every device that has it already.
    #[test]
    fn the_layouts_are_the_agreed_ones() {
        // Slot choice, both slots, settings, crash records, update progress, factory data. 0 is
        // for what Nano does not have.
        for (layout, largest_kib, starts) in [
            (NANO, 188, [0, 0x1_0000, 0, 0xA000, 0xC000, 0, 0xE000]),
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
                layout.slot_choice().map_or(0, |part| part.start),
                layout.boot.slot_a,
                layout.boot.slot_b.map_or(0, |b| b.start),
                layout.settings.start,
                layout.crash_and_logs.start,
                layout.update_progress.map_or(0, |part| part.start),
                layout.factory_data.start,
            ];
            assert_eq!(found, starts, "{}", layout.name);
            assert_eq!(layout.program_limit, largest_kib * KIB);
        }
    }

    /// A test never erases more than one sector, and never one that holds something else than settings.
    #[test]
    fn tests_have_a_sector_of_their_own_or_one_of_the_settings() {
        for layout in &ALL {
            let sector = layout.test_sector();
            assert_eq!(sector.size(), SECTOR, "{}", layout.name);
            for part in parts(layout) {
                let apart = sector.end <= part.start || part.end <= sector.start;
                let own = layout.spare_test_sector == Some(part) || layout.settings == part;
                assert!(apart || own, "{} {part:x?}", layout.name);
            }
        }
        assert_eq!(MICRO.test_sector(), Region::new(0x1_9000, 0x1_A000));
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
        assert!(FlashLayout::named("edge").is_none());
    }
}
