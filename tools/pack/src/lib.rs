//! Turns programs into the bytes that belong in flash, and checks them with the code that
//! the bootloader itself uses. `auris-pack` and `auris build` share it.

use std::{convert::Infallible, error::Error};

use auris_boot::{Choice, Flash, ImageRecord, Selection, Slot};
use auris_chip_esp32::{
    LAYOUT, TARGET,
    image::{self, HEADER_LEN, Header, Load, SEGMENT_HEADER_LEN},
};
use sha2::{Digest, Sha256};

/// Where the ROM of the ESP32 looks for the bootloader.
const BOOTLOADER: u32 = 0x1000;

/// The record that goes with a program. `name` is what messages call the program.
pub fn record(name: &str, bytes: Vec<u8>, version: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    if bytes.is_empty()
        || !bytes.len().is_multiple_of(4)
        || bytes.len() > LAYOUT.max_image() as usize
    {
        return Err(format!("{name} is {} bytes, which a slot cannot hold", bytes.len()).into());
    }
    // Slots start on a page boundary, as this file does, so the answer is the same there.
    let length = bytes.len() as u32;
    let mut file = FlashFile(bytes);
    if length < HEADER_LEN || !image::loadable(&mut file, 0, length)? {
        return Err(format!("{name} is not a program that the ESP32 bootloader can load").into());
    }
    let record = ImageRecord {
        target: TARGET,
        length,
        version: parse_version(version)?,
        sha256: Sha256::digest(&file.0).into(),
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

/// Flash from its start to the end of slot A: the bootloader, no selected slot, the program
/// and its record. The rest is empty.
pub fn flash_image(
    bootloader: &[u8],
    program: &[u8],
    record: &[u8],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let slot = LAYOUT.slot(Slot::A);
    let record_at = LAYOUT.image_record(Slot::A);
    let mut flash = vec![0xFF; (slot + LAYOUT.slot_size) as usize];
    for (name, bytes, start, end) in [
        ("bootloader", bootloader, BOOTLOADER, LAYOUT.selection[0]),
        ("program", program, slot, record_at),
        ("record", record, record_at, slot + LAYOUT.slot_size),
    ] {
        flash[start as usize..end as usize]
            .get_mut(..bytes.len())
            .ok_or_else(|| format!("the {name} is {} bytes, which is too long", bytes.len()))?
            .copy_from_slice(bytes);
    }
    Ok(flash)
}

/// A part of flash, from `start` up to but not including `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub name: &'static str,
    pub start: u32,
    /// None is the end of flash.
    pub end: Option<u32>,
}

const fn region(name: &'static str, start: u32, end: u32) -> Region {
    Region {
        name,
        start,
        end: Some(end),
    }
}

/// The end of the slot choice. Calibration and factory data follow.
const CHOICE_END: u32 = LAYOUT.selection[1] + LAYOUT.sector_size;
const SLOT_A_END: u32 = LAYOUT.slots[0] + LAYOUT.slot_size;

/// The parts of a `flash_image` to write to a board, in this order: the bootloader is
/// replaced only when a complete program is in place. Its part has an empty slot choice, so
/// that an update in slot B does not start any more.
pub const WRITTEN: [Region; 2] = [
    region(
        "program and its record, slot A",
        LAYOUT.slots[0],
        SLOT_A_END,
    ),
    region("bootloader and empty slot choice", BOOTLOADER, CHOICE_END),
];

/// Everything else.
pub const KEPT: [Region; 3] = [
    region("reserved", 0, BOOTLOADER),
    region(
        "radio calibration and factory data",
        CHOICE_END,
        LAYOUT.slots[0],
    ),
    Region {
        name: "slot B, settings, crash records and the rest",
        start: SLOT_A_END,
        end: None,
    },
];

/// A flash image in memory, to run the bootloader's own code on it.
pub struct FlashFile(Vec<u8>);

/// What the bootloader does at a reset.
pub struct Start {
    pub choice: Choice,
    pub loads: Vec<Load>,
    pub entry: u32,
}

impl FlashFile {
    pub fn new(name: &str, bytes: Vec<u8>) -> Result<Self, Box<dyn Error>> {
        let end = LAYOUT.slot(Slot::B) + LAYOUT.slot_size;
        if bytes.len() < end as usize {
            return Err(format!("{name} ends before the last slot, at {end:#x}").into());
        }
        Ok(Self(bytes))
    }

    /// The same, with nothing in the rest of flash.
    pub fn padded(mut bytes: Vec<u8>) -> Self {
        let end = (LAYOUT.slot(Slot::B) + LAYOUT.slot_size) as usize;
        bytes.resize(bytes.len().max(end), 0xFF);
        Self(bytes)
    }

    /// Resets the chip once. Uses up a trial, as on a board.
    pub fn reset(&mut self) -> Result<Start, Box<dyn Error>> {
        let choice = auris_boot::choose(self, &LAYOUT).map_err(|e| format!("{e:?}"))?;
        let slot = LAYOUT.slot(choice.slot);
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

impl Flash for FlashFile {
    type Error = Infallible;
    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, Self::Error> {
        image::loadable(self, offset, length)
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
        buf.copy_from_slice(&self.0[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error> {
        for (old, new) in self.0[offset as usize..].iter_mut().zip(data) {
            *old &= new;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), Self::Error> {
        self.0[offset as usize..][..LAYOUT.sector_size as usize].fill(0xFF);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use auris_boot::Reason;

    use super::*;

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

    fn refusal(bytes: Vec<u8>, version: &str) -> String {
        record("app.bin", bytes, version).unwrap_err().to_string()
    }

    #[test]
    fn broken_programs_are_refused() {
        assert!(record("app.bin", program(), "1.2.3").is_ok());
        for length in [0, 41, LAYOUT.max_image() as usize + 4] {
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
            assert!(record("app.bin", program(), version).is_err(), "{version}");
        }
    }

    #[test]
    fn the_bootloader_starts_the_flash_image() {
        let record = record("app.bin", program(), "1.2.3").unwrap();
        let flash = flash_image(&[1; 16], &program(), &record).unwrap();
        assert_eq!(flash.len(), 0x10_0000);
        assert_eq!(flash[0x1000..0x1010], [1; 16]);
        assert!(flash[..0x1000].iter().all(|b| *b == 0xFF));
        assert!(flash[0x1010..0x2_0000].iter().all(|b| *b == 0xFF));
        assert!(FlashFile::new("flash.bin", flash.clone()).is_err());

        let mut board = FlashFile::padded(flash.clone());
        for _ in 0..3 {
            let start = board.reset().unwrap();
            assert_eq!(start.choice.slot, Slot::A);
            assert_eq!(start.choice.reason, Reason::Fallback);
            assert_eq!(start.choice.image.version, [1, 2, 3]);
            assert_eq!((start.loads.len(), start.entry), (1, 0x4008_0000));
        }

        let mut damaged = flash;
        damaged[0x2_0000 + 34] ^= 1;
        assert!(FlashFile::padded(damaged).reset().is_err());
    }

    /// Section 5.1 of the PRD has the same addresses.
    #[test]
    fn calibration_and_factory_data_are_not_written() {
        let range = |r: Region| (r.start, r.end);
        assert_eq!(
            WRITTEN.map(range),
            [(0x2_0000, Some(0x10_0000)), (0x1000, Some(0x1_2000))]
        );
        let mut all = [&WRITTEN[..], &KEPT[..]].concat();
        all.sort_by_key(|r| r.start);
        assert_eq!(all[0].start, 0);
        assert!(all.windows(2).all(|w| w[0].end == Some(w[1].start)));
        assert_eq!(all[4].end, None);
    }

    /// Two writes give the same start as the whole image, whatever was in flash before.
    #[test]
    fn an_old_update_does_not_start_after_the_two_writes() {
        let new = record("app.bin", program(), "1.2.3").unwrap();
        let new = flash_image(&[1; 16], &program(), &new).unwrap();
        let old = record("app.bin", program(), "9.0.0").unwrap();
        let mut board = FlashFile::padded(vec![0xFF; 0x1000]);
        let slot_b = LAYOUT.slot(Slot::B) as usize;
        board.0[slot_b..][..program().len()].copy_from_slice(&program());
        let record_b = LAYOUT.image_record(Slot::B) as usize;
        board.0[record_b..][..old.len()].copy_from_slice(&old);
        let choice = select("b", "1").unwrap();
        board.0[LAYOUT.selection[0] as usize..][..choice.len()].copy_from_slice(&choice);
        assert_eq!(
            FlashFile(board.0.clone()).reset().unwrap().choice.slot,
            Slot::B
        );

        for part in WRITTEN {
            let range = part.start as usize..part.end.unwrap() as usize;
            board.0[range.clone()].copy_from_slice(&new[range]);
        }
        for _ in 0..3 {
            let choice = board.reset().unwrap().choice;
            assert_eq!((choice.slot, choice.image.version), (Slot::A, [1, 2, 3]));
        }
    }

    #[test]
    fn parts_never_overlap() {
        let record = record("app.bin", program(), "1.2.3").unwrap();
        assert!(flash_image(&[0; 0xF000], &program(), &record).is_ok());
        let error = flash_image(&[0; 0xF001], &program(), &record).unwrap_err();
        assert!(error.to_string().contains("the bootloader is 61441 bytes"));
        assert!(flash_image(&[], &vec![0; 0xD_F001], &record).is_err());
    }
}
