//! Reads the ESP32 program format: a header, then segments of address, length and data.

use auris_boot::{BOOTLOADER_MARK_LEN, Flash};

pub const HEADER_LEN: u32 = 24;
pub const SEGMENT_HEADER_LEN: u32 = 8;
pub const PAGE: u32 = 0x1_0000;
const MAX_SEGMENTS: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BadHeader,
    /// A segment runs past the end of the image.
    TooLong,
    /// A segment would land outside the memory that firmware may use.
    BadAddress(u32),
    Misaligned(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub segments: u8,
    pub entry: u32,
}

impl Header {
    pub fn parse(b: &[u8; HEADER_LEN as usize]) -> Result<Self, Error> {
        let entry = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        // 0xE9 marks the format, and chip ID 0 is the original ESP32.
        if b[0] != 0xE9 || b[12] != 0 || b[13] != 0 || b[1] == 0 || b[1] > MAX_SEGMENTS {
            return Err(Error::BadHeader);
        }
        if !within(entry, 4, IRAM) && !within(entry, 4, CODE_IN_FLASH) {
            return Err(Error::BadAddress(entry));
        }
        Ok(Self {
            segments: b[1],
            entry,
        })
    }
}

/// What to do with one segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// Copy `length` bytes from `flash` to `address`.
    Copy {
        address: u32,
        flash: u32,
        length: u32,
    },
    /// Make `pages` flash pages from `flash` readable at `address`.
    Map {
        address: u32,
        flash: u32,
        pages: u32,
    },
    /// Filler between segments.
    Skip,
}

type Range = (u32, u32);
const DATA_IN_FLASH: Range = (0x3F40_0000, 0x3F80_0000);
const CODE_IN_FLASH: Range = (0x400D_0000, 0x4040_0000);
const IRAM: Range = (0x4008_0000, 0x400A_0000);
/// Leaves out the ROM's own data and stacks on both sides, and with them the bootloader.
const DRAM: Range = (0x3FFB_0000, 0x3FFE_0000);
const RTC_FAST_CODE: Range = (0x400C_0000, 0x400C_2000);
const RTC_FAST_DATA: Range = (0x3FF8_0000, 0x3FF8_2000);
const RTC_SLOW: Range = (0x5000_0000, 0x5000_2000);
const COPY_TO: [Range; 5] = [IRAM, DRAM, RTC_FAST_CODE, RTC_FAST_DATA, RTC_SLOW];

fn within(address: u32, length: u32, (start, end): Range) -> bool {
    address >= start && address.checked_add(length).is_some_and(|last| last <= end)
}

/// Plans one segment. `at` is where its header sits in the image. Returns the plan and
/// where the next segment header sits.
pub fn plan(
    header: &[u8; SEGMENT_HEADER_LEN as usize],
    slot: u32,
    at: u32,
    image_length: u32,
) -> Result<(Load, u32), Error> {
    let address = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    let data = at + SEGMENT_HEADER_LEN;
    let next = data.checked_add(length).ok_or(Error::TooLong)?;
    if next > image_length {
        return Err(Error::TooLong);
    }
    // Then the next header is aligned too, as reading flash needs.
    if !length.is_multiple_of(4) {
        return Err(Error::Misaligned(address));
    }
    let flash = slot + data;

    let load = if address == 0 || length == 0 {
        Load::Skip
    } else if within(address, length, DATA_IN_FLASH) || within(address, length, CODE_IN_FLASH) {
        let offset = address % PAGE;
        if flash % PAGE != offset {
            return Err(Error::Misaligned(address));
        }
        Load::Map {
            address: address - offset,
            flash: flash - offset,
            pages: (offset + length).div_ceil(PAGE),
        }
    } else if COPY_TO.iter().any(|&range| within(address, length, range)) {
        if !address.is_multiple_of(4) {
            return Err(Error::Misaligned(address));
        }
        Load::Copy {
            address,
            flash,
            length,
        }
    } else {
        return Err(Error::BadAddress(address));
    };
    Ok((load, next))
}

/// Whether every segment of the program at `slot` could be loaded.
pub fn loadable<F: Flash>(flash: &mut F, slot: u32, length: u32) -> Result<bool, F::Error> {
    let mut bytes = [0; HEADER_LEN as usize];
    flash.read(slot, &mut bytes)?;
    let Ok(header) = Header::parse(&bytes) else {
        return Ok(false);
    };
    let mut at = HEADER_LEN;
    for _ in 0..header.segments {
        if at + SEGMENT_HEADER_LEN > length {
            return Ok(false);
        }
        let mut bytes = [0; SEGMENT_HEADER_LEN as usize];
        flash.read(slot + at, &mut bytes)?;
        match plan(&bytes, slot, at, length) {
            Ok((_, next)) => at = next,
            Err(_) => return Ok(false),
        }
    }
    Ok(true)
}

/// The number of the bootloader in this flash. It is at the start of its first segment, where
/// `boot.x` puts it. The ROM needs the bootloader at the same place in every layout.
pub fn bootloader_number<F: Flash>(flash: &mut F) -> Result<u32, F::Error> {
    let mut mark = [0; BOOTLOADER_MARK_LEN];
    let at = crate::BOOTLOADER.start + HEADER_LEN + SEGMENT_HEADER_LEN;
    flash.read(at, &mut mark)?;
    Ok(auris_boot::bootloader_number(&mark))
}

/// Comes before the key of signed start.
pub const START_KEY_MAGIC: &[u8; 8] = b"startkey";

/// The SHA-256 of the key that programs have to be signed with, from the first bytes of a bootloader.
/// None if signed start is off. It is behind the bootloader's number.
pub fn start_key(bootloader: &[u8]) -> Option<[u8; 32]> {
    let at = HEADER_LEN as usize + SEGMENT_HEADER_LEN as usize + BOOTLOADER_MARK_LEN;
    let mark = bootloader.get(at..)?.strip_prefix(START_KEY_MAGIC)?;
    mark.first_chunk().copied()
}

/// Whether these are the first bytes of an Auris bootloader. Not for one from before there were numbers.
pub fn is_bootloader(bytes: &[u8]) -> bool {
    let mark = bytes.get(HEADER_LEN as usize + SEGMENT_HEADER_LEN as usize..);
    let mark = mark.and_then(|mark| mark.first_chunk());
    bytes.first() == Some(&0xE9) && mark.is_some_and(|m| auris_boot::bootloader_number(m) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOT: u32 = 0x2_0000;

    fn segment(address: u32, length: u32) -> [u8; 8] {
        let mut b = [0; 8];
        b[..4].copy_from_slice(&address.to_le_bytes());
        b[4..].copy_from_slice(&length.to_le_bytes());
        b
    }

    #[test]
    fn the_start_key_is_behind_the_number() {
        let at = 24 + 8 + 12;
        let mut bootloader = [0x5A; 84];
        assert_eq!(start_key(&bootloader), None);
        bootloader[at..at + 8].copy_from_slice(START_KEY_MAGIC);
        assert_eq!(start_key(&bootloader), Some([0x5A; 32]));
        assert_eq!(start_key(&bootloader[..83]), None);
        assert_eq!(start_key(&bootloader[..30]), None);
    }

    #[test]
    fn an_erased_or_foreign_start_is_no_bootloader() {
        let mut bytes = [0; 44];
        bytes[0] = 0xE9;
        assert!(!is_bootloader(&bytes));
        for (to, word) in bytes[32..]
            .chunks_mut(4)
            .zip(auris_boot::bootloader_mark(1))
        {
            to.copy_from_slice(&word.to_ne_bytes());
        }
        assert!(is_bootloader(&bytes));
        assert!(!is_bootloader(&bytes[..43]));
        assert!(!is_bootloader(&[]));
        assert!(!is_bootloader(&[0xFF; 4096]));
        bytes[0] = 0xFF;
        assert!(!is_bootloader(&bytes));
    }

    /// The segments that the bare start program had on the real board.
    #[test]
    fn plans_the_bare_start_image() {
        let segments = [
            (
                0x3F40_0020,
                0x1BA8,
                Load::Map {
                    address: 0x3F40_0000,
                    flash: SLOT,
                    pages: 1,
                },
            ),
            (
                0x3FFC_0000,
                0x508,
                Load::Copy {
                    address: 0x3FFC_0000,
                    flash: 0x2_1BD0,
                    length: 0x508,
                },
            ),
            (
                0x4008_0000,
                0x1B64,
                Load::Copy {
                    address: 0x4008_0000,
                    flash: 0x2_20E0,
                    length: 0x1B64,
                },
            ),
            (0, 0xC3CC, Load::Skip),
            (
                0x400D_0020,
                0x4CBC,
                Load::Map {
                    address: 0x400D_0000,
                    flash: 0x3_0000,
                    pages: 1,
                },
            ),
        ];
        let mut at = HEADER_LEN;
        for (address, length, expected) in segments {
            let (load, next) = plan(&segment(address, length), SLOT, at, 0x1_5000).unwrap();
            assert_eq!(load, expected);
            at = next;
        }
    }

    /// The segments of `hello`, linked by auris-sections.x. The code follows the constants, so
    /// both need the same page.
    #[test]
    fn maps_one_page_for_constants_and_code() {
        let map = |address, flash, pages| Load::Map {
            address,
            flash,
            pages,
        };
        for (constants, code, expected) in [
            (0x1CD8, 0x400D_1D00, map(0x400D_0000, SLOT, 1)),
            // The constants fill a page and end in the next one, and so does the code.
            (0x1_1000, 0x400D_1028, map(0x400D_0000, SLOT + PAGE, 2)),
            // Only the header of the code is left in the page of the constants.
            (0xFFD8, 0x400D_0000, map(0x400D_0000, SLOT + PAGE, 1)),
        ] {
            let segment_a = segment(0x3F40_0020, constants);
            let (load, at) = plan(&segment_a, SLOT, HEADER_LEN, 0x4_0000).unwrap();
            let pages = (0x20 + constants).div_ceil(PAGE);
            assert_eq!(load, map(0x3F40_0000, SLOT, pages));
            let length = if constants < PAGE / 2 { 0x44A8 } else { 0xF800 };
            let (load, _) = plan(&segment(code, length), SLOT, at, 0x4_0000).unwrap();
            assert_eq!(load, expected, "{constants:#x}");
        }
    }

    #[test]
    fn refuses_memory_that_is_not_the_firmwares() {
        // The bootloader's code and data, ROM data, registers, and a range that wraps.
        for address in [
            0x4007_8000,
            0x3FFF_0000,
            0x3FFA_E000,
            0x3FF4_8000,
            0xFFFF_FFF0,
        ] {
            let got = plan(&segment(address, 64), SLOT, HEADER_LEN, 0x1000);
            assert_eq!(got, Err(Error::BadAddress(address)));
        }
        // Starts inside instruction RAM but runs past its end.
        let got = plan(&segment(0x4009_FFF0, 64), SLOT, HEADER_LEN, 0x1000);
        assert_eq!(got, Err(Error::BadAddress(0x4009_FFF0)));
    }

    #[test]
    fn refuses_bad_lengths_and_alignment() {
        let at = HEADER_LEN;
        assert_eq!(
            plan(&segment(0x3FFC_0000, 0x1000), SLOT, at, 0x1000),
            Err(Error::TooLong)
        );
        assert_eq!(
            plan(&segment(0x3FFC_0000, u32::MAX), SLOT, at, 0x1000),
            Err(Error::TooLong)
        );
        let odd = Err(Error::Misaligned(0x3FFC_0002));
        assert_eq!(plan(&segment(0x3FFC_0002, 8), SLOT, at, 0x1000), odd);
        // Also in filler and in code that stays in flash.
        let short = Err(Error::Misaligned(0));
        assert_eq!(plan(&segment(0, 7), SLOT, at, 0x1000), short);
        let short = Err(Error::Misaligned(0x400D_0020));
        assert_eq!(plan(&segment(0x400D_0020, 7), SLOT, at, 0x1000), short);
        let shifted = Err(Error::Misaligned(0x400D_0000));
        assert_eq!(plan(&segment(0x400D_0000, 8), SLOT, at, 0x1000), shifted);
        // The place has to fit in a page of 64 KiB, not only in a sector.
        let sector = Err(Error::Misaligned(0x400D_1020));
        assert_eq!(plan(&segment(0x400D_1020, 8), SLOT, at, 0x1000), sector);
    }

    struct Bytes(std::vec::Vec<u8>);

    impl Flash for Bytes {
        type Error = core::convert::Infallible;
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
            buf.copy_from_slice(&self.0[(offset - SLOT) as usize..][..buf.len()]);
            Ok(())
        }
        fn program(&mut self, _: u32, _: &[u8]) -> Result<(), Self::Error> {
            unreachable!()
        }
        fn erase_sector(&mut self, _: u32) -> Result<(), Self::Error> {
            unreachable!()
        }
    }

    /// Whatever the headers say: a program that is not refused stays away from the bootloader
    /// and the ROM's memory, and shows only flash of its own slot.
    #[test]
    fn wrong_headers_reach_nothing_of_others() {
        // Constants, code in the same page, data and code in RAM.
        let parts = [
            (0x3F40_0020, 0x1000),
            (0x400D_1028, 0x2000),
            (0x3FFC_0000, 0x100),
            (0x4008_0000, 0x400),
        ];
        let mut good = std::vec![0; HEADER_LEN as usize];
        good[..2].copy_from_slice(&[0xE9, parts.len() as u8]);
        good[4..8].copy_from_slice(&0x400D_1028u32.to_le_bytes());
        let mut words = std::vec![0, 4];
        for (address, length) in parts {
            words.extend([good.len(), good.len() + 4]);
            good.extend(segment(address, length));
            good.resize(good.len() + length as usize, 0);
        }
        let length = good.len() as u32;
        assert_eq!(loadable(&mut Bytes(good.clone()), SLOT, length), Ok(true));
        for short in (HEADER_LEN..length).step_by(4) {
            assert_eq!(loadable(&mut Bytes(good.clone()), SLOT, short), Ok(false));
        }

        let borders = [
            0,
            SEGMENT_HEADER_LEN,
            PAGE,
            length,
            0x3F40_0000,
            0x3F80_0000,
            0x3FF8_0000,
            0x3FFA_E000,
            0x3FFB_0000,
            0x3FFE_0000,
            0x3FFF_0000,
            0x4007_8000,
            0x4008_0000,
            0x400A_0000,
            0x400D_0000,
            0x4040_0000,
            0x8000_0000,
        ];
        let mut accepted = 0;
        for word in words {
            for value in borders.iter().flat_map(|border| {
                [-0x1000, -4, -1, 0, 4, 0x20, 0x28, 0x1028].map(|by| border.wrapping_add_signed(by))
            }) {
                let mut bytes = Bytes(good.clone());
                bytes.0[word..word + 4].copy_from_slice(&value.to_le_bytes());
                if !loadable(&mut bytes, SLOT, length).unwrap() {
                    continue;
                }
                accepted += 1;
                let mut at = HEADER_LEN;
                for _ in 0..bytes.0[1] {
                    let header = bytes.0[at as usize..][..8].try_into().unwrap();
                    let (load, next) = plan(&header, SLOT, at, length).unwrap();
                    match load {
                        Load::Copy {
                            address, length, ..
                        } => {
                            let end = address + length;
                            // The ROM's data and stacks with the bootloader's data behind them,
                            // and the cache with the bootloader's code behind it.
                            for (from, to) in [
                                (0x3FFA_E000, 0x3FFB_0000),
                                (0x3FFE_0000, 0x4000_0000),
                                (0x4007_0000, 0x4008_0000),
                            ] {
                                assert!(end <= from || address >= to, "{load:x?}");
                            }
                        }
                        Load::Map { flash, pages, .. } => {
                            let pages_of_image = length.div_ceil(PAGE);
                            assert!(flash >= SLOT, "{load:x?}");
                            assert!((flash - SLOT) / PAGE + pages <= pages_of_image, "{load:x?}");
                        }
                        Load::Skip => {}
                    }
                    at = next;
                }
            }
        }
        // Another address in the same memory is fine, so some have to pass.
        assert!(accepted > 20, "{accepted}");
    }

    #[test]
    fn checks_the_header() {
        let mut b = [0; HEADER_LEN as usize];
        b[0] = 0xE9;
        b[1] = 5;
        b[4..8].copy_from_slice(&0x4008_1234u32.to_le_bytes());
        assert_eq!(
            Header::parse(&b),
            Ok(Header {
                segments: 5,
                entry: 0x4008_1234
            })
        );
        b[12] = 9; // ESP32-S3
        assert_eq!(Header::parse(&b), Err(Error::BadHeader));
        b[12] = 0;
        b[1] = 17;
        assert_eq!(Header::parse(&b), Err(Error::BadHeader));
        b[1] = 1;
        b[4..8].copy_from_slice(&0x3FFC_0000u32.to_le_bytes());
        assert_eq!(Header::parse(&b), Err(Error::BadAddress(0x3FFC_0000)));
    }
}
