//! Turns programs into the bytes that belong in flash, and checks them with the code that
//! the bootloader itself uses. `auris-pack` and `auris build` share it.

use std::{convert::Infallible, error::Error};

use auris_boot::{Choice, Flash, ImageRecord, Selection, Signature, Slot, StartKey};
use auris_chip_esp32::image::{self, HEADER_LEN, Header, Load, SEGMENT_HEADER_LEN};
pub use auris_chip_esp32::{
    image::{is_bootloader, start_key as bootloader_start_key},
    layout::{self, FlashLayout},
};
use sha2::{Digest, Sha256};

pub mod log;
pub mod signing;

/// The record that goes with a program. `name` is what messages call the program.
pub fn record(
    layout: &FlashLayout,
    name: &str,
    bytes: Vec<u8>,
    version: &str,
) -> Result<Vec<u8>, Box<dyn Error>> {
    if bytes.is_empty()
        || !bytes.len().is_multiple_of(4)
        || bytes.len() > layout.boot.max_image() as usize
    {
        return Err(format!("{name} is {} bytes, which a slot cannot hold", bytes.len()).into());
    }
    // Slots start on a page boundary, as this file does, so the answer is the same there.
    let length = bytes.len() as u32;
    let mut file = FlashFile {
        layout,
        bytes,
        start_key: None,
    };
    if length < HEADER_LEN || !image::loadable(&mut file, 0, length)? {
        return Err(format!("{name} is not a program that the ESP32 bootloader can load").into());
    }
    let record = ImageRecord {
        target: layout.boot.target,
        length,
        version: parse_version(version)?,
        sha256: Sha256::digest(&file.bytes).into(),
    };
    Ok(record.to_bytes().to_vec())
}

/// Reads a version such as 1.2.3.
pub fn parse_version(version: &str) -> Result<[u16; 3], Box<dyn Error>> {
    let parts = version
        .split('.')
        .map(str::parse)
        .collect::<Result<Vec<u16>, _>>()?;
    Ok(parts.try_into().map_err(|_| "a version has three parts")?)
}

/// The record that selects a slot for a trial.
pub fn select(slot: &str, sequence: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let slot = match slot {
        "a" => Slot::A,
        "b" => Slot::B,
        _ => return Err("the slot is a or b".into()),
    };
    Ok(Selection::new(sequence.parse()?, slot).to_bytes().to_vec())
}

/// The size of the flash in KiB for the header of an image, on a chip with `chip_kib`. The ROM
/// loads the bootloader with it, and the bootloader then sets its own. It is what the
/// bootloader will say, but never more than the chip has. The header knows nothing below 1 MiB,
/// and 1 MiB is enough for the first 64 KiB of a smaller flash.
pub fn header_kib(layout: &FlashLayout, chip_kib: u32) -> u32 {
    (layout.visible / 1024).min(chip_kib).max(1024)
}

/// Flash from its start to the end of slot A: the bootloader, no selected slot, the program
/// and its record. The rest is empty.
pub fn flash_image(
    layout: &FlashLayout,
    bootloader: &[u8],
    program: &[u8],
    record: &[u8],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut flash = vec![0xFF; layout.boot.slot_region(Slot::A).end as usize];
    let parts = [("bootloader", bootloader, layout.bootloader)];
    let slot = slot_parts(layout, Slot::A, program, record);
    for (name, bytes, region) in parts.into_iter().chain(slot) {
        put(&mut flash, name, bytes, region)?;
    }
    Ok(flash)
}

/// The whole of one slot with a program and its record, as an update leaves it.
pub fn slot_image(
    layout: &FlashLayout,
    slot: Slot,
    program: &[u8],
    record: &[u8],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let whole = layout.boot.slot_region(slot);
    let mut flash = vec![0xFF; whole.end as usize];
    for (name, bytes, region) in slot_parts(layout, slot, program, record) {
        put(&mut flash, name, bytes, region)?;
    }
    Ok(flash.split_off(whole.start as usize))
}

type Part<'a> = (&'static str, &'a [u8], auris_boot::Region);

fn slot_parts<'a>(
    layout: &FlashLayout,
    slot: Slot,
    program: &'a [u8],
    record: &'a [u8],
) -> [Part<'a>; 2] {
    let whole = layout.boot.slot_region(slot);
    let record_at = layout.boot.image_record(slot);
    let region = auris_boot::Region::new;
    [
        ("program", program, region(whole.start, record_at)),
        ("record", record, region(record_at, whole.end)),
    ]
}

fn put(
    flash: &mut [u8],
    name: &str,
    bytes: &[u8],
    region: auris_boot::Region,
) -> Result<(), Box<dyn Error>> {
    flash[region.start as usize..region.end as usize]
        .get_mut(..bytes.len())
        .ok_or_else(|| format!("the {name} is {} bytes, which is too long", bytes.len()))?
        .copy_from_slice(bytes);
    Ok(())
}

/// A part of flash, from `start` up to but not including `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub name: &'static str,
    pub start: u32,
    /// None is the end of flash.
    pub end: Option<u32>,
}

fn region(name: &'static str, start: u32, end: u32) -> Region {
    Region {
        name,
        start,
        end: Some(end),
    }
}

/// The parts of a `flash_image` to write to a board, in this order: the bootloader is
/// replaced only when a complete program is in place. If there is a slot B, the part of the
/// bootloader has an empty slot choice, so that an update in slot B does not start any more.
pub fn written(layout: &FlashLayout) -> [Region; 2] {
    let slot = layout.boot.slot_region(Slot::A);
    let boot = layout.bootloader;
    [
        region("program and its record, slot A", slot.start, slot.end),
        match layout.slot_choice() {
            Some(choice) => region("bootloader and empty slot choice", boot.start, choice.end),
            None => region("bootloader", boot.start, boot.end),
        },
    ]
}

/// Everything else.
pub fn kept(layout: &FlashLayout) -> Vec<Region> {
    let slot = layout.boot.slot_region(Slot::A);
    let two_slots = layout.boot.slot_b.is_some();
    let boot_end = layout
        .slot_choice()
        .map_or(layout.bootloader.end, |c| c.end);
    let mut kept = vec![region("reserved", 0, layout.bootloader.start)];
    if boot_end < slot.start {
        let name = match two_slots {
            true => "radio calibration and factory data",
            false => "settings, crash records and factory data",
        };
        kept.push(region(name, boot_end, slot.start));
    }
    if layout.size < layout.visible {
        kept.push(Region {
            name: "slot B, settings, crash records and the rest",
            start: slot.end,
            end: None,
        });
    } else {
        if two_slots {
            let name = "slot B, settings, crash records and factory data";
            kept.push(region(name, slot.end, layout.size));
        }
        kept.push(Region {
            name: "not used by this profile",
            start: layout.size,
            end: None,
        });
    }
    kept
}

fn last_slot(layout: &FlashLayout) -> auris_boot::Region {
    let slot = layout.boot.slots().last().expect("there is always slot A");
    layout.boot.slot_region(*slot)
}

/// The SHA-256 of the key that programs in this flash have to be signed with. None if signed start is
/// off in its bootloader.
pub fn start_key(layout: &FlashLayout, flash: &[u8]) -> Option<[u8; 32]> {
    bootloader_start_key(flash.get(layout.bootloader.start as usize..)?)
}

/// A flash image in memory, to run the bootloader's own code on it.
pub struct FlashFile<'a> {
    layout: &'a FlashLayout,
    bytes: Vec<u8>,
    start_key: Option<BuiltIn>,
}

/// The key of signed start in the bootloader of a flash image.
struct BuiltIn([u8; 32]);

impl StartKey for BuiltIn {
    fn signed(&mut self, hash: &[u8; 32], signature: &Signature) -> bool {
        signing::verify(hash, signature, &self.0).unwrap_or_else(|e| {
            eprintln!("cannot check a signature: {e}");
            false
        })
    }
}

/// What the bootloader does at a reset.
pub struct Start {
    pub choice: Choice,
    pub loads: Vec<Load>,
    pub entry: u32,
}

impl<'a> FlashFile<'a> {
    pub fn new(
        layout: &'a FlashLayout,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<Self, Box<dyn Error>> {
        let end = last_slot(layout).end;
        if bytes.len() < end as usize {
            return Err(format!("{name} ends before the last slot, at {end:#x}").into());
        }
        Ok(Self::padded(layout, bytes))
    }

    /// The same, with nothing in the rest of flash.
    pub fn padded(layout: &'a FlashLayout, mut bytes: Vec<u8>) -> Self {
        let end = last_slot(layout).end as usize;
        bytes.resize(bytes.len().max(end), 0xFF);
        let start_key = start_key(layout, &bytes).map(BuiltIn);
        Self {
            layout,
            bytes,
            start_key,
        }
    }

    /// Resets the chip once. Uses up a trial, as on a board.
    pub fn reset(&mut self) -> Result<Start, Box<dyn Error>> {
        let layout = self.layout;
        let choice = auris_boot::choose(self, &layout.boot).map_err(|e| format!("{e:?}"))?;
        let slot = self.layout.boot.slot(choice.slot);
        let mut bytes = [0; HEADER_LEN as usize];
        self.read(slot, &mut bytes)?;
        let header = Header::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let mut at = HEADER_LEN;
        let mut loads = Vec::new();
        for _ in 0..header.segments {
            let mut bytes = [0; SEGMENT_HEADER_LEN as usize];
            self.read(slot + at, &mut bytes)?;
            let (load, next) =
                image::plan(&bytes, slot, at, choice.image.length).map_err(|e| format!("{e:?}"))?;
            loads.push(load);
            at = next;
        }
        Ok(Start {
            choice,
            loads,
            entry: header.entry,
        })
    }
}

impl Flash for FlashFile<'_> {
    type Error = Infallible;
    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, Self::Error> {
        image::loadable(self, offset, length)
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
        buf.copy_from_slice(&self.bytes[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error> {
        for (old, new) in self.bytes[offset as usize..].iter_mut().zip(data) {
            *old &= new;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), Self::Error> {
        self.bytes[offset as usize..][..self.layout.boot.sector_size as usize].fill(0xFF);
        Ok(())
    }
    fn start_key(&mut self) -> Option<&mut dyn StartKey> {
        self.start_key.as_mut().map(|key| key as &mut dyn StartKey)
    }
}

#[cfg(test)]
mod tests {
    use auris_boot::Reason;

    use super::{layout::*, *};

    /// One segment of 8 bytes for data RAM.
    fn program() -> Vec<u8> {
        let mut bytes = vec![0; HEADER_LEN as usize];
        bytes[..2].copy_from_slice(&[0xE9, 1]);
        bytes[4..8].copy_from_slice(&0x4008_0000u32.to_le_bytes());
        bytes.extend(0x3FFB_0000u32.to_le_bytes());
        bytes.extend(8u32.to_le_bytes());
        bytes.extend([7; 8]);
        bytes
    }

    /// The layouts that take an update into another slot.
    fn two_slots() -> impl Iterator<Item = &'static FlashLayout> {
        ALL.iter().filter(|layout| layout.boot.slot_b.is_some())
    }

    fn refusal(bytes: Vec<u8>, version: &str) -> String {
        record(&MICRO, "app.bin", bytes, version)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn broken_programs_are_refused() {
        assert!(record(&MICRO, "app.bin", program(), "1.2.3").is_ok());
        for length in [0, 41, MICRO.boot.max_image() as usize + 4] {
            let message = format!("app.bin is {length} bytes, which a slot cannot hold");
            assert_eq!(refusal(vec![0; length], "1.2.3"), message);
        }
        let not_a_program = "app.bin is not a program that the ESP32 bootloader can load";
        let noise = (0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8);
        assert_eq!(refusal(noise.collect(), "1.2.3"), not_a_program);
        // Cut off in the data, in the segment header and in the program header.
        for length in [36, 28, 24, 4] {
            let short = program()[..length].to_vec();
            assert_eq!(refusal(short, "1.2.3"), not_a_program, "{length}");
        }
    }

    #[test]
    fn a_version_is_three_plain_numbers() {
        assert_eq!(parse_version("0.1.65535").unwrap(), [0, 1, 65535]);
        for version in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.65536",
            "0.1.0-beta.1",
            "-1.0.0",
        ] {
            assert!(parse_version(version).is_err(), "{version}");
            assert!(
                record(&MICRO, "app.bin", program(), version).is_err(),
                "{version}"
            );
        }
    }

    #[test]
    fn the_bootloader_starts_the_flash_image() {
        let record = record(&MICRO, "app.bin", program(), "1.2.3").unwrap();
        let flash = flash_image(&MICRO, &[1; 16], &program(), &record).unwrap();
        assert_eq!(flash.len(), 0x10_0000);
        assert_eq!(flash[0x1000..0x1010], [1; 16]);
        assert!(flash[..0x1000].iter().all(|b| *b == 0xFF));
        assert!(flash[0x1010..0x2_0000].iter().all(|b| *b == 0xFF));
        assert!(FlashFile::new(&MICRO, "flash.bin", flash.clone()).is_err());

        let mut board = FlashFile::padded(&MICRO, flash.clone());
        for _ in 0..3 {
            let start = board.reset().unwrap();
            assert_eq!(start.choice.slot, Slot::A);
            assert_eq!(start.choice.reason, Reason::Fallback);
            assert_eq!(start.choice.image.version, [1, 2, 3]);
            assert_eq!((start.loads.len(), start.entry), (1, 0x4008_0000));
        }

        let mut damaged = flash;
        damaged[0x2_0000 + 34] ^= 1;
        assert!(FlashFile::padded(&MICRO, damaged).reset().is_err());
    }

    fn range(region: &Region) -> (u32, Option<u32>) {
        (region.start, region.end)
    }

    /// Section 5.1 of the PRD has the same addresses for Micro.
    #[test]
    fn calibration_and_factory_data_are_not_written() {
        assert_eq!(
            written(&MICRO).each_ref().map(range),
            [(0x2_0000, Some(0x10_0000)), (0x1000, Some(0x1_2000))]
        );
        assert_eq!(
            written(&LITE_1M).each_ref().map(range),
            [(0x1_0000, Some(0x8_0000)), (0x1000, Some(0x1_0000))]
        );
        assert_eq!(
            written(&LITE_512K).each_ref().map(range),
            [(0x1_0000, Some(0x4_0000)), (0x1000, Some(0x1_0000))]
        );
        assert_eq!(
            written(&NANO).each_ref().map(range),
            [(0x1_0000, Some(0x4_0000)), (0x1000, Some(0xA000))]
        );
        for layout in &ALL {
            let mut all = [&written(layout)[..], &kept(layout)].concat();
            all.sort_by_key(|r| r.start);
            assert_eq!(all[0].start, 0);
            assert!(all.windows(2).all(|w| w[0].end == Some(w[1].start)));
            assert_eq!(all.last().unwrap().end, None);
            for region in written(layout) {
                assert!(region.end.unwrap() <= layout.size, "{}", layout.name);
                let data = [layout.settings, layout.crash_and_logs, layout.factory_data];
                for data in data.into_iter().chain(layout.update_progress) {
                    assert!(region.end.unwrap() <= data.start || region.start >= data.end);
                }
            }
        }
    }

    #[test]
    fn the_header_never_says_more_than_the_chip_has() {
        // Micro says what the chip has, as before there were other profiles.
        assert_eq!(header_kib(&MICRO, 4096), 4096);
        assert_eq!(header_kib(&MICRO, 2048), 2048);
        assert_eq!(header_kib(&LITE_1M, 4096), 1024);
        assert_eq!(header_kib(&LITE_1M, 1024), 1024);
        // There is no smaller number in the format.
        assert_eq!(header_kib(&LITE_512K, 4096), 1024);
        assert_eq!(header_kib(&LITE_512K, 512), 1024);
        assert_eq!(header_kib(&NANO, 4096), 1024);
        assert_eq!(header_kib(&NANO, 256), 1024);
    }

    /// A board as `auris flash` leaves it, whatever was in flash before. `writes` is how many
    /// of the two get there.
    fn flash(layout: &FlashLayout, board: &mut [u8], version: &str, writes: usize) {
        let record = record(layout, "app.bin", program(), version).unwrap();
        let new = flash_image(layout, &[1; 16], &program(), &record).unwrap();
        for part in &written(layout)[..writes] {
            let range = part.start as usize..part.end.unwrap() as usize;
            board[range.clone()].copy_from_slice(&new[range]);
        }
    }

    /// Puts an update into slot B and selects it, and lets it confirm itself or not.
    fn update(layout: &FlashLayout, board: &mut Vec<u8>, version: &str, confirms: bool) {
        let record = record(layout, "app.bin", program(), version).unwrap();
        let new = slot_image(layout, Slot::B, &program(), &record).unwrap();
        let start = layout.boot.slot(Slot::B) as usize;
        board[start..][..new.len()].copy_from_slice(&new);
        let mut file = FlashFile::padded(layout, std::mem::take(board));
        auris_boot::select(&mut file, &layout.boot, Slot::B).unwrap();
        if confirms {
            assert_eq!(file.reset().unwrap().choice.reason, Reason::Trial);
            auris_boot::confirm(&mut file, &layout.boot, Slot::B).unwrap();
        }
        *board = file.bytes;
    }

    const CHIP: usize = 4 << 20;

    /// Two writes give the same start as the whole image, whatever was in flash before.
    #[test]
    fn an_old_update_does_not_start_after_the_two_writes() {
        for layout in two_slots() {
            let mut board = vec![0x55; CHIP];
            flash(layout, &mut board, "1.0.0", 2);
            update(layout, &mut board, "9.0.0", true);
            let mut file = FlashFile::padded(layout, board);
            assert_eq!(file.reset().unwrap().choice.slot, Slot::B);
            flash(layout, &mut file.bytes, "1.2.3", 2);
            for _ in 0..3 {
                let choice = file.reset().unwrap().choice;
                assert_eq!((choice.slot, choice.image.version), (Slot::A, [1, 2, 3]));
            }
        }
    }

    #[test]
    fn a_failed_update_goes_back_in_every_layout_with_two_slots() {
        for layout in two_slots() {
            let mut board = vec![0x55; CHIP];
            flash(layout, &mut board, "1.0.0", 2);
            update(layout, &mut board, "2.0.0", false);
            let before = board.clone();
            let mut file = FlashFile::padded(layout, board);
            let first = file.reset().unwrap().choice;
            assert_eq!((first.slot, first.reason), (Slot::B, Reason::Trial));
            for _ in 0..3 {
                let choice = file.reset().unwrap().choice;
                assert_eq!((choice.slot, choice.image.version), (Slot::A, [1, 0, 0]));
            }
            let outside = layout.size as usize..;
            assert!(file.bytes[outside.clone()] == before[outside]);
        }
    }

    /// Every way from one layout to another, from a board that has crash records, and runs an
    /// update in slot B if there is one.
    #[test]
    fn a_board_can_change_its_layout() {
        for old in &ALL {
            for new in ALL.iter().filter(|new| new.name != old.name) {
                let name = format!("{} to {}", old.name, new.name);
                let mut board = vec![0x55; CHIP];
                flash(old, &mut board, "1.0.0", 2);
                let mut running = [1, 0, 0];
                if old.boot.slot_b.is_some() {
                    update(old, &mut board, "2.0.0", true);
                    running = [2, 0, 0];
                }
                let mut file = FlashFile::padded(old, board);
                crashes(old).store(&mut file, crash("old")).unwrap();

                // The cable goes after the first write, so the old bootloader is still there. It
                // starts a whole program of its own layout or none at all.
                let mut half = FlashFile::padded(old, file.bytes.clone());
                flash(new, &mut half.bytes, "3.0.0", 1);
                match half.reset() {
                    Ok(start) => {
                        assert_eq!(start.choice.image.target, old.boot.target, "{name}");
                        assert_eq!(start.choice.image.version, running, "{name}");
                    }
                    Err(e) => assert_eq!(e.to_string(), "NothingToStart", "{name}"),
                }

                let mut file = FlashFile::padded(new, file.bytes);
                flash(new, &mut file.bytes, "3.0.0", 2);
                for _ in 0..3 {
                    let choice = file.reset().unwrap().choice;
                    assert_eq!(choice.image.version, [3, 0, 0], "{name}");
                    assert_eq!(choice.slot, Slot::A, "{name}");
                }
                // What the old layout left at the new place is no crash record, and does not
                // stop new ones.
                let area = crashes(new);
                assert_eq!(area.latest(&mut file).unwrap(), None, "{name}");
                area.store(&mut file, crash("new")).unwrap();
                let found = area.latest(&mut file).unwrap().unwrap();
                assert_eq!(found.message.as_str(), "new", "{name}");
                assert!(file.reset().is_ok(), "{name}");
                if new.boot.slot_b.is_none() {
                    continue;
                }
                // An update still works, and still goes back.
                update(new, &mut file.bytes, "4.0.0", false);
                assert_eq!(file.reset().unwrap().choice.slot, Slot::B, "{name}");
                assert_eq!(file.reset().unwrap().choice.slot, Slot::A, "{name}");
            }
        }
    }

    /// The cable comes off after every sector of `auris flash`, on a board of every layout. The
    /// sectors that are not written yet hold what was there, or are erased already. The board starts
    /// a whole program of its own bootloader's layout, or says that there is none. Then the next
    /// `auris flash` repairs it.
    #[test]
    fn a_cable_that_comes_off_never_leaves_garbage() {
        // Longer than two sectors, and different in all of them.
        let program = |seed: u32| {
            let mut bytes = program();
            bytes[28..32].copy_from_slice(&10_000u32.to_le_bytes());
            bytes.truncate(32);
            bytes.extend((0..10_000).map(|i| ((i * seed) >> 8) as u8));
            bytes
        };
        let image = |layout: &FlashLayout, version: &str, seed| {
            let record = record(layout, "app.bin", program(seed), version).unwrap();
            flash_image(layout, &[1; 5000], &program(seed), &record).unwrap()
        };
        let sector = LITE_1M.boot.sector_size as usize;
        for old in &ALL {
            for new in &ALL {
                for erased in [false, true] {
                    let name = format!("{} to {}, erased: {erased}", old.name, new.name);
                    let before = image(old, "1.0.0", 77);
                    let after = image(new, "3.0.0", 99);
                    let mut board = FlashFile::padded(old, before);
                    board.bytes.resize(CHIP, 0x55);
                    let [slot, boot] =
                        written(new).map(|part| part.start as usize..part.end.unwrap() as usize);
                    if erased {
                        board.bytes[slot.clone()].fill(0xFF);
                    }
                    let (mut started, mut nothing) = (0, 0);
                    for at in slot.step_by(sector) {
                        board.bytes[at..at + sector].copy_from_slice(&after[at..at + sector]);
                        match board.reset() {
                            Ok(start) => {
                                let image = start.choice.image;
                                assert_eq!(image.target, old.boot.target, "{name}");
                                assert!([[1, 0, 0], [3, 0, 0]].contains(&image.version));
                                started += 1;
                            }
                            Err(e) => {
                                assert_eq!(e.to_string(), "NothingToStart", "{name}");
                                nothing += 1;
                            }
                        }
                    }
                    if old.name == new.name {
                        // Nothing starts before the last sector, which has the record.
                        assert_eq!(started, 1, "{name}");
                    }
                    assert!(nothing > 0, "{name}");
                    // Half a bootloader is up to the ROM. This is the next `auris flash`.
                    let mut board = FlashFile::padded(new, board.bytes);
                    let [slot, _] = written(new);
                    for part in [slot.start as usize..slot.end.unwrap() as usize, boot] {
                        board.bytes[part.clone()].copy_from_slice(&after[part]);
                    }
                    let choice = board.reset().unwrap().choice;
                    assert_eq!(choice.image.version, [3, 0, 0], "{name}");
                    assert_eq!(choice.slot, Slot::A, "{name}");
                }
            }
        }
    }

    fn crashes(layout: &FlashLayout) -> auris_crash::Area {
        auris_crash::Area {
            start: layout.crash_and_logs.start,
            sectors: layout.crash_and_logs.size() / layout.boot.sector_size,
            sector_size: layout.boot.sector_size,
        }
    }

    fn crash(message: &str) -> auris_crash::Record {
        let thread = auris_crash::Text::new("main");
        auris_crash::Record::new(auris_crash::Kind::Panic, 1, thread, message)
    }

    /// Such a program would look for its slot and its crash records in the wrong places.
    #[test]
    fn a_program_of_another_layout_never_starts() {
        for layout in &ALL {
            for other in ALL.iter().filter(|other| other.name != layout.name) {
                let foreign = record(other, "app.bin", program(), "1.0.0").unwrap();
                let flash = flash_image(layout, &[1; 16], &program(), &foreign).unwrap();
                let before = flash.clone();
                let mut board = FlashFile::padded(layout, flash);
                let error = board.reset().err().unwrap().to_string();
                assert_eq!(error, "NothingToStart", "{} {}", layout.name, other.name);
                if layout.boot.slot_b.is_none() {
                    continue;
                }
                // Nor can an update select it.
                let slot = slot_image(layout, Slot::B, &program(), &foreign).unwrap();
                let start = layout.boot.slot(Slot::B) as usize;
                board.bytes[start..][..slot.len()].copy_from_slice(&slot);
                let selected = auris_boot::select(&mut board, &layout.boot, Slot::B);
                assert_eq!(selected, Err(auris_boot::Error::InvalidImage));
                assert!(board.bytes[..before.len()] == before);
            }
        }
    }

    /// The tools refuse to make a record for such a program, but the bootloader must not rely on it.
    #[test]
    fn a_program_that_cannot_be_loaded_never_starts() {
        for layout in &ALL {
            // Data for the memory of the bootloader itself.
            let mut wrong = program();
            wrong[24..28].copy_from_slice(&0x3FFF_0000u32.to_le_bytes());
            assert!(record(layout, "app.bin", wrong.clone(), "1.2.3").is_err());
            let right = ImageRecord {
                target: layout.boot.target,
                length: wrong.len() as u32,
                version: [1, 2, 3],
                sha256: Sha256::digest(&wrong).into(),
            };
            let flash = flash_image(layout, &[1; 16], &wrong, &right.to_bytes()).unwrap();
            let error = FlashFile::padded(layout, flash).reset().err().unwrap();
            assert_eq!(error.to_string(), "NothingToStart", "{}", layout.name);
        }
    }

    #[test]
    fn a_slot_holds_its_limit_and_not_one_word_more() {
        for layout in &ALL {
            let record = record(layout, "app.bin", program(), "1.2.3").unwrap();
            let most = layout.boot.max_image() as usize;
            for &slot in layout.boot.slots() {
                let image = slot_image(layout, slot, &vec![0; most], &record).unwrap();
                assert_eq!(image.len(), layout.boot.slot_size as usize);
                assert!(slot_image(layout, slot, &vec![0; most + 4], &record).is_err());
            }
            let long = vec![0; most + 4];
            let error = super::record(layout, "app.bin", long, "1.2.3").unwrap_err();
            assert!(error.to_string().contains("which a slot cannot hold"));
        }
    }

    #[test]
    fn parts_never_overlap() {
        for layout in &ALL {
            let record = record(layout, "app.bin", program(), "1.2.3").unwrap();
            let most = layout.bootloader.size() as usize;
            let image =
                |bootloader: usize| flash_image(layout, &vec![0; bootloader], &program(), &record);
            assert!(image(most).is_ok());
            let error = image(most + 1).unwrap_err().to_string();
            assert!(error.contains(&format!("the bootloader is {} bytes", most + 1)));
        }
    }
}
