//! Keeps the result of the radio's calibration in flash. With it, the next start only checks and
//! corrects, instead of measuring everything again.
//!
//! The record holds the version of the closed calibration library and the address of the chip,
//! because the data of another version or another chip is useless.

use auris_boot::{Flash, crc32};
use auris_chip_esp32::FLASH;

/// The sector that the flash layout reserves for this.
pub const AT: u32 = FLASH
    .radio_calibration
    .expect("the layout of this profile has no place for a radio")
    .start;

/// What `register_chipv7_phy` fills in. Its content is up to the closed library.
pub(crate) const DATA_LEN: usize = 1904;
const MAGIC: [u8; 4] = *b"AUCA";
/// Magic number, version, address, 2 empty bytes.
const HEADER: usize = 16;
const CHECKED: usize = HEADER + DATA_LEN;
const LEN: usize = CHECKED + 4;

/// What the data belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub library: u32,
    pub address: [u8; 6],
}

impl Owner {
    fn header(self) -> [u8; HEADER] {
        let mut header = [0; HEADER];
        header[..4].copy_from_slice(&MAGIC);
        header[4..8].copy_from_slice(&self.library.to_le_bytes());
        header[8..14].copy_from_slice(&self.address);
        header
    }
}

/// The record as it is in flash. The library reads the data as words, so it is aligned.
#[repr(C, align(4))]
pub(crate) struct Record([u8; LEN]);

impl Record {
    pub const EMPTY: Self = Self([0; LEN]);

    pub fn data(&mut self) -> &mut [u8] {
        &mut self.0[HEADER..CHECKED]
    }

    /// Reads the record. Returns false and leaves the data empty if there is none for `owner`, or
    /// if it is damaged.
    pub fn load<F: Flash>(&mut self, flash: &mut F, owner: Owner) -> Result<bool, F::Error> {
        let read = flash.read(AT, &mut self.0);
        let good = read.is_ok()
            && self.0[..HEADER] == owner.header()
            && self.0[CHECKED..] == crc32(&self.0[..CHECKED]).to_le_bytes();
        if !good {
            self.0.fill(0);
        }
        read.map(|()| good)
    }

    /// Writes the record. Power can fail at any point: the checksum then refuses what is there.
    pub fn store<F: Flash>(&mut self, flash: &mut F, owner: Owner) -> Result<(), F::Error> {
        self.0[..HEADER].copy_from_slice(&owner.header());
        let checksum = crc32(&self.0[..CHECKED]);
        self.0[CHECKED..].copy_from_slice(&checksum.to_le_bytes());
        flash.erase_sector(AT)?;
        flash.program(AT, &self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: Owner = Owner {
        library: 4860,
        address: [1, 2, 3, 4, 5, 6],
    };

    /// The sector at `AT`, which stops working after some writes.
    struct Sector {
        bytes: [u8; 4096],
        works_for: usize,
    }

    impl Sector {
        fn new() -> Self {
            Self {
                bytes: [0xFF; 4096],
                works_for: usize::MAX,
            }
        }
    }

    impl Flash for Sector {
        type Error = ();
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), ()> {
            assert_eq!(offset, AT);
            buf.copy_from_slice(&self.bytes[..buf.len()]);
            Ok(())
        }
        fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
            assert_eq!(offset, AT);
            assert!(data.len().is_multiple_of(4));
            for (to, from) in self.bytes.iter_mut().zip(data) {
                if self.works_for == 0 {
                    return Err(());
                }
                self.works_for -= 1;
                *to &= from;
            }
            Ok(())
        }
        fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
            assert_eq!(offset, AT);
            self.bytes.fill(0xFF);
            Ok(())
        }
    }

    fn filled() -> Record {
        let mut record = Record::EMPTY;
        for (n, byte) in record.data().iter_mut().enumerate() {
            *byte = n as u8;
        }
        record
    }

    #[test]
    fn data_comes_back() {
        let mut flash = Sector::new();
        let mut record = Record::EMPTY;
        assert_eq!(record.load(&mut flash, OWNER), Ok(false));
        filled().store(&mut flash, OWNER).unwrap();
        assert_eq!(record.load(&mut flash, OWNER), Ok(true));
        assert_eq!(record.data(), filled().data());
        // Over an older record too.
        record.data()[0] = 77;
        record.store(&mut flash, OWNER).unwrap();
        assert_eq!(record.load(&mut flash, OWNER), Ok(true));
        assert_eq!(record.data()[0], 77);
    }

    #[test]
    fn refuses_another_chip_and_another_library() {
        let mut flash = Sector::new();
        filled().store(&mut flash, OWNER).unwrap();
        let mut address = OWNER.address;
        address[5] += 1;
        let library = OWNER.library + 1;
        for other in [Owner { address, ..OWNER }, Owner { library, ..OWNER }] {
            let mut record = filled();
            assert_eq!(record.load(&mut flash, other), Ok(false));
            assert!(record.data().iter().all(|&byte| byte == 0));
        }
    }

    #[test]
    fn refuses_damage() {
        let mut flash = Sector::new();
        filled().store(&mut flash, OWNER).unwrap();
        let mut record = Record::EMPTY;
        for at in 0..LEN {
            flash.bytes[at] ^= 1;
            assert_eq!(record.load(&mut flash, OWNER), Ok(false), "{at}");
            flash.bytes[at] ^= 1;
        }
    }

    #[test]
    fn refuses_a_record_that_was_cut_off() {
        for written in 0..LEN {
            let mut flash = Sector::new();
            flash.works_for = written;
            assert_eq!(filled().store(&mut flash, OWNER), Err(()));
            let mut record = Record::EMPTY;
            assert_eq!(record.load(&mut flash, OWNER), Ok(false));
        }
    }
}
