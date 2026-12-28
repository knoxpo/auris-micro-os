//! What a release says about itself, and its bytes.
//!
//! The bytes are CBOR: a map with the keys 1 to 14 in this order, each exactly once, and every
//! number in its shortest form. So each manifest has exactly one encoding, and anything else is
//! refused.
//!
//! | Key | Field | Type |
//! |---|---|---|
//! | 1 | Format version, 1 | number |
//! | 2 | Product | text, 1 to 32 visible ASCII characters |
//! | 3 | Board revisions | array of 1 to 8 numbers up to 65535, rising |
//! | 4 | Target | number |
//! | 5 | Image size in bytes | number |
//! | 6 | SHA-256 of the image | 32 bytes |
//! | 7 | Firmware version | array of 3 numbers up to 65535 |
//! | 8 | Security epoch | number |
//! | 9 | Oldest bootloader | number |
//! | 10 | Settings version | number |
//! | 11 | Flash layout version | number |
//! | 12 | Release sequence number | number |
//! | 13 | Build ID | text, as the product |
//! | 14 | Key ID | number |
//!
//! Numbers have at most 32 bits.

/// No manifest is longer.
pub const MAX_MANIFEST: usize = 256;
const FORMAT: u32 = 1;
const FIELDS: u32 = 14;
const MAX_TEXT: usize = 32;
const MAX_BOARDS: usize = 8;

// The major types of CBOR that are used here.
const NUMBER: u8 = 0;
const BYTES: u8 = 2;
const TEXT: u8 = 3;
const ARRAY: u8 = 4;
const MAP: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manifest<'a> {
    pub product: &'a str,
    pub boards: Boards,
    pub target: u32,
    pub size: u32,
    pub sha256: [u8; 32],
    /// Major, minor and patch.
    pub version: [u16; 3],
    /// Raised when older firmware must not come back, for example after a security fault.
    pub epoch: u32,
    pub oldest_bootloader: u32,
    pub settings: u32,
    pub flash_layout: u32,
    pub release: u32,
    pub build: &'a str,
    /// Which key signed it.
    pub key: u32,
}

/// The board revisions that an image runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boards {
    list: [u16; MAX_BOARDS],
    count: usize,
}

impl Boards {
    /// One to eight revisions, each larger than the one before.
    pub fn new(revisions: &[u16]) -> Option<Self> {
        let mut list = [0; MAX_BOARDS];
        list.get_mut(..revisions.len())?.copy_from_slice(revisions);
        let good = !revisions.is_empty() && revisions.is_sorted_by(|a, b| a < b);
        good.then_some(Self {
            list,
            count: revisions.len(),
        })
    }

    pub fn as_slice(&self) -> &[u16] {
        &self.list[..self.count]
    }
}

impl<'a> Manifest<'a> {
    /// Reads a manifest. None for anything that [`encode`](Self::encode) would not write.
    pub fn decode(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() > MAX_MANIFEST {
            return None;
        }
        let mut r = Reader { bytes, key: 0 };
        if r.head(MAP)? != FIELDS || r.number()? != FORMAT {
            return None;
        }
        // The order of these lines is the order of the keys.
        let manifest = Self {
            product: r.text()?,
            boards: r.boards()?,
            target: r.number()?,
            size: r.number()?,
            sha256: r.sha256()?,
            version: r.version()?,
            epoch: r.number()?,
            oldest_bootloader: r.number()?,
            settings: r.number()?,
            flash_layout: r.number()?,
            release: r.number()?,
            build: r.text()?,
            key: r.number()?,
        };
        r.bytes.is_empty().then_some(manifest)
    }

    /// Writes the manifest and returns its bytes. None if a text is not allowed.
    pub fn encode<'b>(&self, buffer: &'b mut [u8; MAX_MANIFEST]) -> Option<&'b [u8]> {
        if !is_text(self.product.as_bytes()) || !is_text(self.build.as_bytes()) {
            return None;
        }
        let mut w = Writer {
            buffer,
            length: 0,
            key: 0,
        };
        w.head(MAP, FIELDS);
        w.number(FORMAT);
        w.text(self.product);
        w.numbers(self.boards.as_slice());
        w.number(self.target);
        w.number(self.size);
        w.key();
        w.head(BYTES, 32);
        w.put(&self.sha256);
        w.numbers(&self.version);
        w.number(self.epoch);
        w.number(self.oldest_bootloader);
        w.number(self.settings);
        w.number(self.flash_layout);
        w.number(self.release);
        w.text(self.build);
        w.number(self.key);
        let Writer { buffer, length, .. } = w;
        Some(&buffer[..length])
    }
}

fn is_text(text: &[u8]) -> bool {
    (1..=MAX_TEXT).contains(&text.len()) && text.iter().all(u8::is_ascii_graphic)
}

struct Reader<'a> {
    bytes: &'a [u8],
    key: u32,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    /// The type and number that every item starts with. Refuses a longer form than needed.
    fn head(&mut self, kind: u8) -> Option<u32> {
        let first = self.take(1)?[0];
        if first >> 5 != kind {
            return None;
        }
        let (length, least) = match first & 0x1F {
            short @ 0..=23 => return Some(short.into()),
            24 => (1, 24),
            25 => (2, 1 << 8),
            26 => (4, 1 << 16),
            _ => return None,
        };
        let value = self
            .take(length)?
            .iter()
            .fold(0, |value, &byte| value << 8 | u32::from(byte));
        (value >= least).then_some(value)
    }

    /// The next key, then the start of its value.
    fn field(&mut self, kind: u8) -> Option<u32> {
        self.key += 1;
        if self.head(NUMBER)? != self.key {
            return None;
        }
        self.head(kind)
    }

    fn number(&mut self) -> Option<u32> {
        self.field(NUMBER)
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = self.field(TEXT)?;
        let text = self.take(length as usize)?;
        if is_text(text) {
            str::from_utf8(text).ok()
        } else {
            None
        }
    }

    fn sha256(&mut self) -> Option<[u8; 32]> {
        let length = self.field(BYTES)?;
        self.take(length as usize)?.try_into().ok()
    }

    fn numbers(&mut self, into: &mut [u16]) -> Option<()> {
        for number in into {
            *number = self.head(NUMBER)?.try_into().ok()?;
        }
        Some(())
    }

    fn boards(&mut self) -> Option<Boards> {
        let count = self.field(ARRAY)? as usize;
        let mut list = [0; MAX_BOARDS];
        let list = list.get_mut(..count)?;
        self.numbers(list)?;
        Boards::new(list)
    }

    fn version(&mut self) -> Option<[u16; 3]> {
        let mut version = [0; 3];
        if self.field(ARRAY)? != 3 {
            return None;
        }
        self.numbers(&mut version)?;
        Some(version)
    }
}

/// The buffer always has room: a test writes the longest manifest there is.
struct Writer<'a> {
    buffer: &'a mut [u8; MAX_MANIFEST],
    length: usize,
    key: u32,
}

impl Writer<'_> {
    fn put(&mut self, bytes: &[u8]) {
        self.buffer[self.length..][..bytes.len()].copy_from_slice(bytes);
        self.length += bytes.len();
    }

    fn head(&mut self, kind: u8, value: u32) {
        let kind = kind << 5;
        let [a, b, c, d] = value.to_be_bytes();
        match value {
            0..24 => self.put(&[kind | d]),
            24..0x100 => self.put(&[kind | 24, d]),
            0x100..0x1_0000 => self.put(&[kind | 25, c, d]),
            _ => self.put(&[kind | 26, a, b, c, d]),
        }
    }

    fn key(&mut self) {
        self.key += 1;
        self.head(NUMBER, self.key);
    }

    fn number(&mut self, value: u32) {
        self.key();
        self.head(NUMBER, value);
    }

    fn text(&mut self, text: &str) {
        self.key();
        self.head(TEXT, text.len() as u32);
        self.put(text.as_bytes());
    }

    fn numbers(&mut self, numbers: &[u16]) {
        self.key();
        self.head(ARRAY, numbers.len() as u32);
        for &number in numbers {
            self.head(NUMBER, number.into());
        }
    }
}
