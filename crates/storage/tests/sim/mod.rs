//! Flash for the tests: an erase sets all bits, a write only clears bits, and the power can go
//! during any of them.
#![allow(dead_code, reason = "each test file uses a part")]

use std::ops::Range;

use auris_boot::{Flash, Region};
use auris_storage::{Area, Layout};

pub const SECTOR: usize = 512;
/// Where the region starts in the data. What comes before and after must never change.
pub const START: usize = 0x1000;
/// As small as it can be, so that rewrites come often.
pub const SMALL: Layout = Layout {
    settings: Area::new(START as u32, 4, SECTOR as u32),
    pairing: Some(Area::new((START + 4 * SECTOR) as u32, 2, SECTOR as u32)),
};
pub const PAIRING: Range<usize> = START + 4 * SECTOR..START + 6 * SECTOR;

/// Numbers that are the same in each run.
#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PowerCut;

/// How much of the interrupted operation reached the flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    Nothing,
    Half,
    /// Each bit that was changing may or may not have made it.
    Scrambled(u64),
    /// Few bits are missing, or few made it.
    Nearly(u64),
    Barely(u64),
    All,
}

#[derive(Clone)]
pub struct Sim {
    pub data: Vec<u8>,
    /// The offset in flash of the first byte in `data`.
    base: usize,
    /// How long the region is, if there is something behind it that must never change.
    region: usize,
    pub sector: usize,
    /// Writes and erases left before the power goes.
    pub left: Option<(usize, Damage)>,
    /// After so many writes and erases, one works and still reports an error.
    pub fail_once: Option<usize>,
    /// How many more after that one do the same.
    pub fail_more: usize,
    pub operations: usize,
    pub erases: Vec<u32>,
    /// This bit does not take part in writes and erases.
    pub stuck: Option<(usize, u8)>,
}

impl Sim {
    pub fn new(size: usize, sector: usize) -> Self {
        let mut data = vec![0xFF; size];
        data[..START].fill(0xA5);
        Self {
            data,
            base: 0,
            region: 6 * SECTOR,
            sector,
            left: None,
            fail_once: None,
            fail_more: 0,
            operations: 0,
            erases: vec![0; size / sector],
            stuck: None,
        }
    }

    /// One region of a larger flash, with a sector on both sides.
    pub fn around(region: Region, sector: usize) -> Self {
        let size = region.size() as usize;
        let mut sim = Self::new(START + size + sector, sector);
        sim.data[START + size..].fill(0x5A);
        sim.base = region.start as usize - START;
        sim.region = size;
        sim
    }

    pub fn small() -> Self {
        let mut sim = Self::new(START + 7 * SECTOR, SECTOR);
        sim.data[START + 6 * SECTOR..].fill(0x5A);
        sim
    }

    pub fn neighbours_are_untouched(&self) -> bool {
        self.data[..START].iter().all(|&b| b == 0xA5)
            && self.data[START + self.region..].iter().all(|&b| b == 0x5A)
    }

    fn apply(&mut self, at: usize, new: Vec<u8>) -> Result<(), PowerCut> {
        self.operations += 1;
        let cut = match &mut self.left {
            None => None,
            Some((0, damage)) => Some(*damage),
            Some((n, _)) => {
                *n -= 1;
                None
            }
        };
        let mut rng = Rng(match cut {
            Some(Damage::Scrambled(s) | Damage::Nearly(s) | Damage::Barely(s)) => s,
            _ => 0,
        });
        let half = new.len() / 2;
        for (i, new) in new.into_iter().enumerate() {
            let old = self.data[at + i];
            // The bits that made it.
            let mask = match cut {
                None | Some(Damage::All) => 0xFF,
                Some(Damage::Nothing) => 0,
                Some(Damage::Half) => u8::from(i < half) * 0xFF,
                Some(Damage::Scrambled(_)) => rng.next() as u8,
                Some(Damage::Nearly(_)) => !(1u32 << rng.below(32)) as u8,
                Some(Damage::Barely(_)) => (1u32 << rng.below(32)) as u8,
            };
            self.data[at + i] = (new & mask) | (old & !mask);
            if let Some((stuck, bit)) = self.stuck
                && stuck == at + i
            {
                self.data[stuck] = (self.data[stuck] & !bit) | (old & bit);
            }
        }
        let fails = self.fail_once == Some(0);
        self.fail_once = self.fail_once.and_then(|n| n.checked_sub(1));
        if fails && self.fail_more > 0 {
            self.fail_more -= 1;
            self.fail_once = Some(0);
        }
        if cut.is_some() || fails {
            Err(PowerCut)
        } else {
            Ok(())
        }
    }
}

impl Flash for Sim {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        assert!(offset.is_multiple_of(4) && buf.len().is_multiple_of(4));
        buf.copy_from_slice(&self.data[offset as usize - self.base..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        assert!(offset.is_multiple_of(4) && data.len().is_multiple_of(4));
        let at = offset as usize - self.base;
        let old = &self.data[at..][..data.len()];
        let new = data.iter().zip(old).map(|(n, o)| n & o).collect();
        self.apply(at, new)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        let at = offset as usize - self.base;
        assert_eq!(at % self.sector, 0);
        self.erases[at / self.sector] += 1;
        self.apply(at, vec![0xFF; self.sector])
    }
}
