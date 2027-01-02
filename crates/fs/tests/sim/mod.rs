//! A disk for the tests, and a picture of all files to compare with.
//!
//! An erase sets all bits, and a write only clears bits. The power can go during any of them.
//! Bits that were changing then read differently each time.
#![allow(dead_code, reason = "each test file uses a part")]

use std::collections::{BTreeMap, BTreeSet};

use auris_fs::{Disk, DiskError, DiskInfo, Error, Fs, Open};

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

/// Does the work with this many different seeds, from this one on. `AURIS_FS_SEEDS` makes the test
/// longer, and `AURIS_FS_FIRST` takes other seeds.
pub fn with_seeds(f: impl Fn(u64)) {
    let number = |name, usual| std::env::var(name).map_or(usual, |n| n.parse().unwrap());
    let first = number("AURIS_FS_FIRST", 0);
    (first..first + number("AURIS_FS_SEEDS", 1)).for_each(|n| f(n * 1000));
}

/// How much of the interrupted write or erase reached the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    Nothing,
    /// All of it, but the power went before the answer.
    All,
    Half,
    /// A stretch somewhere in it.
    Part,
    /// Each bit that was changing reads differently each time.
    Unsure,
    /// Only one bit in about 32 did not make it, and is unsure.
    Nearly,
    /// Only one bit in about 32 changed, and is unsure.
    Barely,
    /// All of it, except for one single bit that is unsure. So a cut unit reads as good at one
    /// time and as bad at another.
    OneBit,
}

pub const DAMAGES: [Damage; 8] = [
    Damage::Nothing,
    Damage::All,
    Damage::Half,
    Damage::Part,
    Damage::Unsure,
    Damage::Nearly,
    Damage::Barely,
    Damage::OneBit,
];

#[derive(Clone)]
pub struct Sim {
    pub data: Vec<u8>,
    /// Bits that read differently each time.
    unsure: Vec<u8>,
    /// Whether this write unit was written since the last erase.
    written: Vec<bool>,
    pub info: DiskInfo,
    pub rng: Rng,
    /// Writes and erases left before the power goes.
    pub left: Option<(usize, Damage)>,
    pub is_off: bool,
    /// Writes and erases left before the driver reports an error for each of them, and for each
    /// `sync`. Nothing arrives then, but everything can still be read.
    pub fails: Option<usize>,
    /// Blocks that keep one bit as it is.
    pub worn: BTreeSet<usize>,
    /// Blocks where the driver itself notices that an erase does not work.
    pub refuses: BTreeSet<usize>,
    /// Blocks where an erase leaves this many bytes as they were, and nobody notices.
    pub lazy: BTreeMap<usize, usize>,
    /// The driver reads back what it writes.
    pub verifies: bool,
    /// The device keeps writes and erases back until a sync, and a cut loses any of them.
    pub reorders: bool,
    /// Where, what, and whether it is an erase.
    waiting: Vec<(usize, Vec<u8>, bool)>,
    pub operations: usize,
    pub reads: usize,
    pub erases: Vec<u32>,
}

impl Sim {
    /// Flash in the chip, with small blocks so that everything happens often.
    pub fn new(blocks: usize, block: usize) -> Self {
        Self::with(blocks, block, 4, true)
    }

    pub fn with(blocks: usize, block: usize, write_unit: usize, erases: bool) -> Self {
        let size = blocks * block;
        Self {
            data: vec![0xFF; size],
            unsure: vec![0; size],
            written: vec![false; size / write_unit],
            info: DiskInfo {
                size: size as u64,
                read_unit: 1,
                write_unit: write_unit as u32,
                erase_unit: block as u32,
                erases,
            },
            rng: Rng(1),
            left: None,
            is_off: false,
            fails: None,
            worn: BTreeSet::new(),
            refuses: BTreeSet::new(),
            lazy: BTreeMap::new(),
            verifies: false,
            reorders: false,
            waiting: Vec::new(),
            operations: 0,
            reads: 0,
            erases: vec![0; blocks],
        }
    }

    pub fn restart(&mut self) {
        self.is_off = false;
        self.left = None;
    }

    fn block(&self) -> usize {
        self.info.erase_unit as usize
    }

    /// Counts a write or an erase. Returns the damage if the power goes now.
    fn count(&mut self) -> Result<Option<Damage>, DiskError> {
        if self.is_off {
            return Err(DiskError::Gone);
        }
        match &mut self.fails {
            Some(0) => return Err(DiskError::Failed),
            Some(n) => *n -= 1,
            None => {}
        }
        self.operations += 1;
        match &mut self.left {
            Some((0, damage)) => {
                self.is_off = true;
                Ok(Some(*damage))
            }
            Some((n, _)) => {
                *n -= 1;
                Ok(None)
            }
            None => Ok(None),
        }
    }

    fn change(&mut self, at: usize, new: &[u8], damage: Option<Damage>) {
        let length = new.len();
        // Counts down to the one bit that is unsure.
        let mut one_bit = usize::MAX;
        if damage == Some(Damage::OneBit) {
            let bits = |(new, old): (&u8, &u8)| (new ^ old).count_ones() as usize;
            let changing = new.iter().zip(&self.data[at..]).map(bits).sum::<usize>();
            one_bit = self.rng.below(changing.max(1));
        }
        let from = self.rng.below(length.max(1));
        let part = from..=from + self.rng.below((length - from).max(1));
        for (i, &new) in new.iter().enumerate() {
            let old = self.data[at + i];
            let one = 1u8 << self.rng.below(8);
            let few = if self.rng.below(4) == 0 { one } else { 0 };
            // The bits that are surely changed, and those that are not sure.
            let (sure, unsure) = match damage {
                None | Some(Damage::All) => (0xFF, 0),
                Some(Damage::Nothing) => (0, 0),
                Some(Damage::Half) if i < length / 2 => (0xFF, 0),
                Some(Damage::Half) => (0, 0),
                Some(Damage::Part) if part.contains(&i) => (0xFF, 0),
                Some(Damage::Part) => (0, 0),
                Some(Damage::Unsure) => (0, 0xFF),
                Some(Damage::Nearly) => (!few, few),
                Some(Damage::Barely) => (0, few),
                Some(Damage::OneBit) => {
                    let bits = (0..8).map(|b| 1 << b).filter(|b| (new ^ old) & b != 0);
                    let bits: Vec<u8> = bits.collect();
                    let bit = bits.get(one_bit).copied().unwrap_or(0);
                    one_bit = one_bit.wrapping_sub(bits.len());
                    (!bit, bit)
                }
            };
            let block = (at + i) / self.block();
            let stuck = u8::from(self.worn.contains(&block) && (at + i) % 16 == 5);
            // A bit that never changes is also never unsure. If it were, a new unit could read as
            // good once and as bad later, which no file system can notice in time.
            let (sure, unsure) = (sure & !stuck, unsure & !stuck);
            self.data[at + i] = new & sure | old & !sure;
            let changing = (new ^ old | self.unsure[at + i]) & unsure;
            self.unsure[at + i] = self.unsure[at + i] & !sure | changing;
        }
    }

    fn power_off(&mut self) {
        for (at, data, erases) in std::mem::take(&mut self.waiting) {
            if self.rng.below(2) == 0 {
                self.apply(at, data, erases);
            }
        }
    }

    /// Does what was kept back. The erase before a write may be lost.
    fn apply(&mut self, at: usize, mut data: Vec<u8>, erases: bool) {
        if self.info.erases && !erases {
            for (new, old) in data.iter_mut().zip(&self.data[at..]) {
                *new &= old;
            }
        }
        self.change(at, &data, None);
    }

    /// What the device would answer now, without the bits that are not sure.
    fn seen(&self, at: usize, length: usize) -> Vec<u8> {
        let mut buf = self.data[at..at + length].to_vec();
        self.add_waiting(at, &mut buf);
        buf
    }

    fn add_waiting(&self, at: usize, buf: &mut [u8]) {
        for (from, data, erases) in &self.waiting {
            for (i, &d) in data.iter().enumerate() {
                if let Some(b) = (from + i).checked_sub(at).and_then(|i| buf.get_mut(i)) {
                    let keeps = self.info.erases && !erases;
                    *b = if keeps { *b & d } else { d };
                }
            }
        }
    }
}

impl Disk for Sim {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(self.info)
    }

    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        if self.is_off {
            return Err(DiskError::Gone);
        }
        self.reads += 1;
        let at = at as usize;
        let end = at + buf.len();
        let data = self.data.get(at..end).ok_or(DiskError::Outside)?;
        buf.copy_from_slice(data);
        for (b, unsure) in buf.iter_mut().zip(&self.unsure[at..end]) {
            if *unsure != 0 {
                *b ^= self.rng.next() as u8 & unsure;
            }
        }
        self.add_waiting(at, buf);
        Ok(())
    }

    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError> {
        let at = at as usize;
        let unit = self.info.write_unit as usize;
        assert!(at.is_multiple_of(unit) && data.len().is_multiple_of(unit));
        assert!(at + data.len() <= self.data.len());
        let damage = self.count()?;
        if self.info.erases {
            let seen = self.seen(at, data.len());
            for u in at / unit..(at + data.len()) / unit {
                // Zeros can go over anything, and so can the same bytes.
                let new = &data[u * unit - at..][..unit];
                let old = &seen[u * unit - at..][..unit];
                let unsure = &self.unsure[u * unit..][..unit];
                let is_same = (0..unit).all(|i| (new[i] ^ old[i]) & !unsure[i] == 0);
                let is_zero = new.iter().all(|&b| b == 0);
                assert!(
                    is_zero || is_same || !self.written[u],
                    "written twice at {at:#x}"
                );
                self.written[u] = true;
            }
            let worn = self.worn.contains(&(at / self.block()));
            assert!(
                worn || data.iter().zip(&seen).all(|(new, old)| new & !old == 0),
                "a 0 cannot become a 1 at {at:#x}"
            );
        }
        if self.reorders {
            // In small parts, or as a whole, so that also the later one of two writes arrives.
            let part = [unit, data.len()][self.rng.below(2)];
            for (i, data) in data.chunks(part).enumerate() {
                self.waiting.push((at + i * part, data.to_vec(), false));
            }
        } else {
            self.change(at, data, damage);
        }
        if damage.is_some() {
            self.power_off();
            return Err(DiskError::Gone);
        }
        if self.verifies && self.seen(at, data.len()) != data {
            return Err(DiskError::NotKept);
        }
        Ok(())
    }

    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError> {
        let (at, length) = (at as usize, length as usize);
        let block = self.block();
        assert!(at.is_multiple_of(block) && length.is_multiple_of(block));
        assert!(at + length <= self.data.len());
        self.erases[at / block] += 1;
        if !self.info.erases {
            // Like a card, which can do this in any order too.
            return self.write(at as u64, &vec![0; length]);
        }
        let damage = self.count()?;
        if self.refuses.contains(&(at / block)) {
            return Err(DiskError::NotKept);
        }
        // From here on, it works.
        let kept = self.lazy.get(&(at / block)).map_or(0, |n| length.min(*n));
        let unit = self.info.write_unit as usize;
        for u in at / unit..(at + kept) / unit {
            // Nothing arrived there before, so it can be written.
            let bytes = u * unit..(u + 1) * unit;
            let is_sure = self.unsure[bytes.clone()].iter().all(|&b| b == 0);
            if is_sure && self.data[bytes].iter().all(|&b| b == 0xFF) {
                self.written[u] = false;
            }
        }
        let (at, length) = (at + kept, length - kept);
        self.written[at / unit..(at + length) / unit].fill(false);
        if self.reorders {
            self.waiting.push((at, vec![0xFF; length], true));
        } else {
            self.change(at, &vec![0xFF; length], damage);
        }
        if damage.is_some() {
            self.power_off();
            return Err(DiskError::Gone);
        }
        Ok(())
    }

    fn sync(&mut self) -> Result<(), DiskError> {
        if self.is_off {
            return Err(DiskError::Gone);
        }
        if self.fails == Some(0) {
            return Err(DiskError::Failed);
        }
        for (at, data, erases) in std::mem::take(&mut self.waiting) {
            self.apply(at, data, erases);
        }
        Ok(())
    }
}

/// Everything on a volume. A folder has no content.
pub type Tree = BTreeMap<String, Option<Vec<u8>>>;

/// Reads everything, and checks sizes, free room and that nothing comes twice.
pub fn tree(fs: &mut Fs, disk: &mut dyn Disk) -> Result<Tree, Error> {
    let mut tree = Tree::new();
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        let mut list = fs.list(disk, &folder)?;
        while let Some(entry) = fs.next_entry(disk, &mut list)? {
            let name = entry.name().expect("names are text");
            let path = if folder.is_empty() {
                name.to_string()
            } else {
                format!("{folder}/{name}")
            };
            assert_eq!(fs.size(disk, &path)?, entry.size);
            let content = if entry.is_folder {
                folders.push(path.clone());
                None
            } else {
                let mut buf = vec![0; entry.size as usize];
                assert_eq!(fs.get(disk, &path, &mut buf)?, buf.len());
                Some(buf)
            };
            assert!(tree.insert(path.clone(), content).is_none(), "{path} twice");
        }
    }
    Ok(tree)
}

/// Checks that the free room is what the files leave.
pub fn check_space(fs: &Fs, info: &DiskInfo, tree: &Tree) {
    let unit = info.write_unit.max(256) as usize;
    let per_block = info.erase_unit as usize / unit;
    let content = unit - 8;
    let files: usize = tree
        .values()
        .flatten()
        .map(|f| (f.len() / content).div_ceil(per_block))
        .sum();
    let free = fs.space() as usize / (per_block * content);
    let blocks = info.size as usize / info.erase_unit as usize;
    if free == 0 {
        assert!(files < blocks);
        return;
    }
    // The log takes some blocks, and as many and one more are kept back.
    let others = blocks - files - free;
    assert!(
        others >= 3 && others % 2 == 1,
        "{blocks} blocks, {files} in files, {free} free"
    );
}

pub fn tree_of(files: &[(&str, Option<&[u8]>)]) -> Tree {
    let entry =
        |(name, content): &(&str, Option<&[u8]>)| (name.to_string(), content.map(<[u8]>::to_vec));
    files.iter().map(entry).collect()
}

/// Appends in pieces through an open file.
pub fn write_all(
    fs: &mut Fs,
    disk: &mut dyn Disk,
    path: &str,
    how: Open,
    parts: &[&[u8]],
) -> Result<(), Error> {
    let mut file = fs.open(disk, path, how)?;
    for part in parts {
        fs.write(disk, &mut file, part)?;
    }
    fs.close(disk, file)
}
