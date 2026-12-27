//! Remembers in flash how far an update got.
//!
//! Records are added one after the other through all sectors of the region, and a sector is
//! erased only when it is reached again. So the wear is spread, and a power cut leaves the
//! record before it. The newest one that is intact counts.

use core::ops::Range;

use auris_boot::{Flash, crc32};

const LEN: usize = 80;
const STEP: u32 = LEN as u32;
const MAGIC: u32 = u32::from_le_bytes(*b"AUP1");

#[derive(Clone, Copy)]
pub struct Record {
    sequence: u32,
    /// Bytes of the image that are in the slot.
    pub written: u32,
    /// SHA-256 of the manifest.
    pub manifest: [u8; 32],
    /// SHA-256 of those bytes of the image.
    pub content: [u8; 32],
}

impl Record {
    fn to_bytes(self) -> [u8; LEN] {
        let mut b = [0; LEN];
        b[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        b[4..8].copy_from_slice(&self.sequence.to_le_bytes());
        b[8..12].copy_from_slice(&self.written.to_le_bytes());
        b[12..44].copy_from_slice(&self.manifest);
        b[44..76].copy_from_slice(&self.content);
        let crc = crc32(&b[..76]);
        b[76..].copy_from_slice(&crc.to_le_bytes());
        b
    }

    fn from_bytes(b: &[u8; LEN]) -> Option<Self> {
        let word = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        if word(0) != MAGIC || word(76) != crc32(&b[..76]) {
            return None;
        }
        let mut record = Self {
            sequence: word(4),
            written: word(8),
            manifest: [0; 32],
            content: [0; 32],
        };
        record.manifest.copy_from_slice(&b[12..44]);
        record.content.copy_from_slice(&b[44..76]);
        Some(record)
    }
}

pub struct Log {
    region: Range<u32>,
    sector: u32,
    /// Where the next record goes. The start of a sector is erased first.
    next: u32,
    sequence: u32,
}

impl Log {
    /// Finds the newest record.
    pub fn open<F: Flash>(
        flash: &mut F,
        region: Range<u32>,
        sector: u32,
    ) -> Result<(Self, Option<Record>), F::Error> {
        let mut log = Self {
            next: region.start,
            region,
            sector,
            sequence: 0,
        };
        let mut newest: Option<(u32, Record)> = None;
        let mut bytes = [0; LEN];
        let mut at = log.region.start;
        loop {
            flash.read(at, &mut bytes)?;
            if let Some(record) = Record::from_bytes(&bytes)
                && newest.is_none_or(|(_, n)| record.sequence > n.sequence)
            {
                newest = Some((at, record));
            }
            at = log.after(at);
            if at == log.region.start {
                break;
            }
        }
        if let Some((at, record)) = newest {
            log.sequence = record.sequence.wrapping_add(1);
            log.next = log.after(at);
            // A write that was cut leaves a place that cannot be used.
            while !log.next.is_multiple_of(sector) {
                flash.read(log.next, &mut bytes)?;
                if bytes == [0xFF; LEN] {
                    break;
                }
                log.next = log.after(log.next);
            }
        }
        Ok((log, newest.map(|(_, record)| record)))
    }

    /// The place after `at`. Records do not cross the end of a sector.
    fn after(&self, at: u32) -> u32 {
        let mut next = at + STEP;
        if next % self.sector + STEP > self.sector {
            next = next.next_multiple_of(self.sector);
        }
        if next < self.region.end {
            next
        } else {
            self.region.start
        }
    }

    pub fn add<F: Flash>(
        &mut self,
        flash: &mut F,
        written: u32,
        manifest: [u8; 32],
        content: [u8; 32],
    ) -> Result<(), F::Error> {
        if self.next.is_multiple_of(self.sector) {
            flash.erase_sector(self.next)?;
        }
        let record = Record {
            sequence: self.sequence,
            written,
            manifest,
            content,
        };
        flash.program(self.next, &record.to_bytes())?;
        self.next = self.after(self.next);
        self.sequence = self.sequence.wrapping_add(1);
        Ok(())
    }
}
