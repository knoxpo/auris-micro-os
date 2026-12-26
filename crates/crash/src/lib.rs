//! Crash records, independent of the chip.
//!
//! Writing flash while the system is failing is unsafe. So a crash only leaves a record in
//! memory that survives the reset, and the next start copies it to flash with [`store`].
//! Each flash sector holds one record, and the newest replaces the oldest.
#![no_std]
#![forbid(unsafe_code)]

use core::fmt;

use auris_boot::{Flash, crc32};

pub const RECORD_LEN: usize = 200;
const MAGIC: u32 = u32::from_le_bytes(*b"AUCR");
const THREAD_LEN: usize = 16;
const MESSAGE_LEN: usize = RECORD_LEN - 4 - 4 - 4 - 8 - THREAD_LEN - 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Panic,
    /// The system hung and the watchdog reset it.
    Watchdog,
}

/// Text of at most `N` bytes. Longer text is cut.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Text<N> {
    pub const EMPTY: Self = Self {
        bytes: [0; N],
        len: 0,
    };

    pub fn new(text: &str) -> Self {
        let mut new = Self::EMPTY;
        // Cutting text is not an error here.
        let _ = fmt::Write::write_str(&mut new, text);
        new
    }

    /// Text that ends at the first zero. Anything that is not UTF-8 is left out.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let valid = match str::from_utf8(&bytes[..end]) {
            Ok(text) => text,
            Err(e) => str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or(""),
        };
        Self::new(valid)
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    pub fn bytes(&self) -> &[u8; N] {
        &self.bytes
    }
}

impl<const N: usize> fmt::Write for Text<N> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let mut end = text.len().min(N - self.len);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.bytes[self.len..][..end].copy_from_slice(&text.as_bytes()[..end]);
        self.len += end;
        if end == text.len() {
            Ok(())
        } else {
            Err(fmt::Error)
        }
    }
}

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: Kind,
    /// Counts the records on this device.
    pub sequence: u32,
    pub uptime_us: u64,
    /// The thread that was running.
    pub thread: Text<THREAD_LEN>,
    pub message: Text<MESSAGE_LEN>,
}

impl Record {
    pub fn to_bytes(&self) -> [u8; RECORD_LEN] {
        let mut bytes = [0; RECORD_LEN];
        let kind: u32 = match self.kind {
            Kind::Panic => 1,
            Kind::Watchdog => 2,
        };
        bytes[..4].copy_from_slice(&MAGIC.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.sequence.to_le_bytes());
        bytes[8..12].copy_from_slice(&kind.to_le_bytes());
        bytes[12..20].copy_from_slice(&self.uptime_us.to_le_bytes());
        bytes[20..36].copy_from_slice(self.thread.bytes());
        bytes[36..196].copy_from_slice(self.message.bytes());
        let crc = crc32(&bytes[..196]);
        bytes[196..].copy_from_slice(&crc.to_le_bytes());
        bytes
    }

    /// `None` if the bytes are not a whole, undamaged record.
    pub fn from_bytes(bytes: &[u8; RECORD_LEN]) -> Option<Self> {
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        if word(0) != MAGIC || word(196) != crc32(&bytes[..196]) {
            return None;
        }
        Some(Self {
            kind: match word(8) {
                1 => Kind::Panic,
                2 => Kind::Watchdog,
                _ => return None,
            },
            sequence: word(4),
            uptime_us: u64::from(word(12)) | u64::from(word(16)) << 32,
            thread: Text::from_bytes(&bytes[20..36]),
            message: Text::from_bytes(&bytes[36..196]),
        })
    }
}

/// Where crash records live in flash.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub start: u32,
    pub sectors: u32,
    pub sector_size: u32,
}

impl Area {
    /// Reads the record in one sector. Damaged and empty sectors have none.
    pub fn read<F: Flash>(&self, flash: &mut F, sector: u32) -> Result<Option<Record>, F::Error> {
        let mut bytes = [0; RECORD_LEN];
        flash.read(self.start + sector * self.sector_size, &mut bytes)?;
        Ok(Record::from_bytes(&bytes))
    }

    fn newest<F: Flash>(&self, flash: &mut F) -> Result<Option<(u32, Record)>, F::Error> {
        let mut newest: Option<(u32, Record)> = None;
        for sector in 0..self.sectors {
            if let Some(record) = self.read(flash, sector)?
                && newest.is_none_or(|(_, n)| record.sequence > n.sequence)
            {
                newest = Some((sector, record));
            }
        }
        Ok(newest)
    }

    pub fn latest<F: Flash>(&self, flash: &mut F) -> Result<Option<Record>, F::Error> {
        Ok(self.newest(flash)?.map(|(_, record)| record))
    }

    /// Adds a record and gives it the next sequence number. A sector that does not keep it
    /// is skipped. A power cut in here can lose this record and the oldest ones, never the
    /// newest one before it.
    pub fn store<F: Flash>(
        &self,
        flash: &mut F,
        record: Record,
    ) -> Result<Record, StoreError<F::Error>> {
        let newest = self.newest(flash)?;
        let (first, sequence, tries) = match &newest {
            Some((sector, newest)) => (sector + 1, newest.sequence + 1, self.sectors - 1),
            None => (0, 1, self.sectors),
        };
        let record = Record { sequence, ..record };
        for sector in (first..first + tries).map(|s| s % self.sectors) {
            let offset = self.start + sector * self.sector_size;
            flash.erase_sector(offset)?;
            flash.program(offset, &record.to_bytes())?;
            if self.read(flash, sector)? == Some(record) {
                return Ok(record);
            }
        }
        Err(StoreError::NotKept)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError<E> {
    Flash(E),
    /// No sector kept the record.
    NotKept,
}

impl<E> From<E> for StoreError<E> {
    fn from(e: E) -> Self {
        StoreError::Flash(e)
    }
}
