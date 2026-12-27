//! Flash in memory: an erase sets all bits, a write only clears some, and the power can go
//! during any of them. The tests of `crates/ota` use it too.

use auris_boot::Flash;

pub const SECTOR: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub struct PowerCut;

/// How much of the interrupted operation reached the flash.
#[derive(Clone, Copy, Debug)]
pub enum Damage {
    Nothing,
    Half,
    Scrambled,
    All,
}
pub const DAMAGE: [Damage; 4] = [
    Damage::Nothing,
    Damage::Half,
    Damage::Scrambled,
    Damage::All,
];

/// What was done to flash, and at which offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Erase(u32),
    Program(u32),
}

#[derive(Clone)]
pub struct Sim {
    pub data: Vec<u8>,
    /// Writes and erases left before the power goes.
    pub left: Option<(usize, Damage)>,
    /// Every write and erase so far, also the one that was cut.
    pub log: Vec<Op>,
}

impl Sim {
    pub fn new(size: usize) -> Self {
        Self {
            data: vec![0xFF; size],
            left: None,
            log: Vec::new(),
        }
    }

    fn apply(&mut self, at: usize, new: Vec<u8>) -> Result<(), PowerCut> {
        let len = new.len();
        let cut = match &mut self.left {
            None => None,
            Some((0, damage)) => Some(*damage),
            Some((n, _)) => {
                *n -= 1;
                None
            }
        };
        let Some(damage) = cut else {
            self.data[at..at + len].copy_from_slice(&new);
            return Ok(());
        };
        let old = self.data[at..at + len].to_vec();
        for i in 0..len {
            self.data[at + i] = match damage {
                Damage::All => new[i],
                Damage::Nothing => old[i],
                Damage::Half => {
                    if i < len / 2 {
                        new[i]
                    } else {
                        old[i]
                    }
                }
                // Each bit that was changing may or may not have made it.
                Damage::Scrambled => {
                    let mask = (i as u8).wrapping_mul(0x9D) ^ 0x5A;
                    (new[i] & mask) | (old[i] & !mask)
                }
            };
        }
        Err(PowerCut)
    }
}

impl Flash for Sim {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        assert!(offset.is_multiple_of(4) && buf.len().is_multiple_of(4));
        buf.copy_from_slice(&self.data[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        assert!(offset.is_multiple_of(4) && data.len().is_multiple_of(4));
        let at = offset as usize;
        let new = data
            .iter()
            .zip(&self.data[at..])
            .map(|(n, o)| n & o)
            .collect();
        self.log.push(Op::Program(offset));
        self.apply(at, new)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        assert_eq!(offset as usize % SECTOR, 0);
        self.log.push(Op::Erase(offset));
        self.apply(offset as usize, vec![0xFF; SECTOR])
    }
}
