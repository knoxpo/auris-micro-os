//! Crash records, independent of the chip.
//!
//! Writing flash while the system is failing is unsafe. So a crash only leaves a record in
//! memory that survives the reset, and the next start copies it to flash with [`Area::store`].
//! Each flash sector holds one record, and the newest replaces the oldest.
//!
//! A record holds names, numbers and the text of the panic. So never put a key or something about
//! the user into that text.
#![no_std]
#![forbid(unsafe_code)]

use core::fmt;

use auris_boot::{Flash, crc32};

pub const RECORD_LEN: usize = 200;
const MAGIC: u32 = u32::from_le_bytes(*b"AUCR");
const THREAD_LEN: usize = 16;
const MESSAGE_LEN: usize = 120;
/// Behind the message and one zero, so that an older version, which has a longer message there,
/// reads the text and nothing else.
const DETAILS: usize = 36 + MESSAGE_LEN + 1;
const HAS_DETAILS: u8 = 1;
const HAS_ADDRESS: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Panic,
    /// The system hung and the watchdog reset it.
    Watchdog,
    /// A thread did not check in with the supervisor in time.
    Deadline,
    /// A new version did not show in time that it works.
    SelfTest,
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
        append(&mut new.bytes, &mut new.len, text);
        new
    }

    /// Text that ends at the first zero. Anything that is not UTF-8 is left out.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self::new(valid(bytes))
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    pub fn bytes(&self) -> &[u8; N] {
        &self.bytes
    }
}

// These two have no `N`, so that they are in a program once and not for each length.
#[inline(never)]
fn valid(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    match str::from_utf8(&bytes[..end]) {
        Ok(text) => text,
        Err(e) => str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or(""),
    }
}

/// Returns whether all of the text had room.
#[inline(never)]
fn append(bytes: &mut [u8], len: &mut usize, text: &str) -> bool {
    let mut end = text.len().min(bytes.len() - *len);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    bytes[*len..][..end].copy_from_slice(&text.as_bytes()[..end]);
    *len += end;
    end == text.len()
}

impl<const N: usize> fmt::Write for Text<N> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if append(&mut self.bytes, &mut self.len, text) {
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
    /// The thread that was running, or the one that was late.
    pub thread: Text<THREAD_LEN>,
    pub message: Text<MESSAGE_LEN>,
    /// The instruction that failed, if there is one.
    pub address: Option<u32>,
    /// The first 8 bytes of the program's SHA-256, or zeros if they are not known.
    pub build: [u8; 8],
    /// The stack of `thread`.
    pub stack: StackUse,
    /// The thread with the least room left on its stack, and that stack.
    pub fullest: (Text<THREAD_LEN>, StackUse),
}

/// The most that a stack ever held, in bytes. Both are 0 if that is not known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StackUse {
    pub used: u16,
    pub size: u16,
}

impl StackUse {
    pub fn new(used: usize, size: usize) -> Self {
        let short = |n: usize| n.min(u16::MAX.into()) as u16;
        Self {
            used: short(used),
            size: short(size),
        }
    }

    fn to_bytes(self) -> [u8; 4] {
        (u32::from(self.used) | u32::from(self.size) << 16).to_le_bytes()
    }

    fn from_word(word: u32) -> Self {
        Self {
            used: word as u16,
            size: (word >> 16) as u16,
        }
    }
}

impl Record {
    /// A record of what is known at once.
    pub fn new(kind: Kind, uptime_us: u64, thread: Text<THREAD_LEN>, message: &str) -> Self {
        Self {
            kind,
            sequence: 0,
            uptime_us,
            thread,
            message: Text::new(message),
            address: None,
            build: [0; 8],
            stack: StackUse::default(),
            fullest: (Text::EMPTY, StackUse::default()),
        }
    }

    /// Adds to the message. What has no room is cut.
    #[inline(never)]
    pub fn add(&mut self, text: fmt::Arguments) {
        let _ = fmt::Write::write_fmt(&mut self.message, text);
    }

    pub fn to_bytes(&self) -> [u8; RECORD_LEN] {
        let mut bytes = [0; RECORD_LEN];
        let kind: u32 = match self.kind {
            Kind::Panic => 1,
            Kind::Watchdog => 2,
            Kind::Deadline => 3,
            Kind::SelfTest => 4,
        };
        bytes[..4].copy_from_slice(&MAGIC.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.sequence.to_le_bytes());
        bytes[8..12].copy_from_slice(&kind.to_le_bytes());
        bytes[12..20].copy_from_slice(&self.uptime_us.to_le_bytes());
        bytes[20..36].copy_from_slice(self.thread.bytes());
        bytes[36..DETAILS - 1].copy_from_slice(self.message.bytes());
        bytes[DETAILS] = HAS_DETAILS;
        if let Some(address) = self.address {
            bytes[DETAILS] |= HAS_ADDRESS;
            bytes[160..164].copy_from_slice(&address.to_le_bytes());
        }
        bytes[164..172].copy_from_slice(&self.build);
        bytes[172..176].copy_from_slice(&self.stack.to_bytes());
        bytes[176..192].copy_from_slice(self.fullest.0.bytes());
        bytes[192..196].copy_from_slice(&self.fullest.1.to_bytes());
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
        // Zero in a record of an older version, unless its message reaches this far. Then there is no
        // zero in front.
        let details = if bytes[DETAILS - 1] == 0 {
            bytes[DETAILS]
        } else {
            0
        };
        let mut record = Self {
            kind: match word(8) {
                1 => Kind::Panic,
                2 => Kind::Watchdog,
                3 => Kind::Deadline,
                4 => Kind::SelfTest,
                _ => return None,
            },
            sequence: word(4),
            uptime_us: u64::from(word(12)) | u64::from(word(16)) << 32,
            thread: Text::from_bytes(&bytes[20..36]),
            message: Text::from_bytes(&bytes[36..196]),
            address: (details & HAS_ADDRESS != 0).then(|| word(160)),
            build: [0; 8],
            stack: StackUse::default(),
            fullest: (Text::EMPTY, StackUse::default()),
        };
        if details & HAS_DETAILS != 0 {
            record.build.copy_from_slice(&bytes[164..172]);
            record.stack = StackUse::from_word(word(172));
            record.fullest = (
                Text::from_bytes(&bytes[176..192]),
                StackUse::from_word(word(192)),
            );
        }
        Some(record)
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

    /// The newest record with a lower sequence number than this, and its sector.
    fn newest_before<F: Flash>(
        &self,
        flash: &mut F,
        before: u32,
    ) -> Result<Option<(u32, Record)>, F::Error> {
        let mut newest: Option<(u32, Record)> = None;
        for sector in 0..self.sectors {
            if let Some(record) = self.read(flash, sector)?
                && record.sequence < before
                && newest.is_none_or(|(_, n)| record.sequence > n.sequence)
            {
                newest = Some((sector, record));
            }
        }
        Ok(newest)
    }

    pub fn latest<F: Flash>(&self, flash: &mut F) -> Result<Option<Record>, F::Error> {
        self.nth_latest(flash, 0)
    }

    /// The record that has `newer` newer ones, so 0 is the latest. Damaged ones do not count.
    pub fn nth_latest<F: Flash>(
        &self,
        flash: &mut F,
        newer: u32,
    ) -> Result<Option<Record>, F::Error> {
        let mut before = u32::MAX;
        for _ in 0..newer {
            match self.newest_before(flash, before)? {
                Some((_, record)) => before = record.sequence,
                None => return Ok(None),
            }
        }
        Ok(self.newest_before(flash, before)?.map(|(_, record)| record))
    }

    /// Adds a record and gives it the next sequence number. A sector that does not keep it
    /// is skipped. A power cut in here can lose this record and the oldest ones, never the
    /// newest one before it.
    pub fn store<F: Flash>(
        &self,
        flash: &mut F,
        record: Record,
    ) -> Result<Record, StoreError<F::Error>> {
        let newest = self.newest_before(flash, u32::MAX)?;
        let (first, sequence, tries) = match &newest {
            Some((sector, newest)) => (sector + 1, newest.sequence + 1, self.sectors - 1),
            None => (0, 1, self.sectors),
        };
        let record = Record { sequence, ..record };
        let bytes = record.to_bytes();
        let mut kept = [0; RECORD_LEN];
        for sector in (first..first + tries).map(|s| s % self.sectors) {
            let offset = self.start + sector * self.sector_size;
            flash.erase_sector(offset)?;
            flash.program(offset, &bytes)?;
            flash.read(offset, &mut kept)?;
            if kept == bytes {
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

// Down here, because the messages of a panic hold line numbers.
impl Kind {
    /// For people, in the middle of a sentence.
    pub fn reason(self) -> &'static str {
        match self {
            Kind::Panic => "panic",
            Kind::Watchdog => "hang",
            Kind::Deadline => "missed deadline",
            Kind::SelfTest => "failed self-test",
        }
    }
}
