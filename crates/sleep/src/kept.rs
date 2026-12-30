//! A value in memory that stays on in deep sleep. After power on, that memory holds noise, and after an
//! update what another program left. So a value counts only with the mark of the program that runs, its
//! length and its check sum.
//!
//! There are two copies. A new value goes over the older one, so the last one stays until the new one is
//! complete, also if the chip restarts in the middle.

use core::sync::atomic::{
    AtomicU32,
    Ordering::{Relaxed, SeqCst},
    compiler_fence,
};

/// Words before the value in each copy: check sum, number and length, and the mark in two.
pub const HEAD: usize = 4;
const CRC: usize = 0;
const NUMBER: usize = 1;
const MARK: usize = 2;

/// The start of the hash of a program. Only zeros mean that nobody could read it, and then nothing counts.
pub type Mark = [u8; 8];

fn half(mark: &Mark, part: usize) -> u32 {
    u32::from_le_bytes(core::array::from_fn(|i| mark[4 * part + i]))
}

/// The common CRC-32, 4 bits at a time.
fn crc_add(mut crc: u32, word: u32) -> u32 {
    const TABLE: [u32; 16] = {
        let mut table = [0; 16];
        let mut i = 0;
        while i < 16 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 4 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    crc ^= word;
    for _ in 0..8 {
        crc = (crc >> 4) ^ TABLE[crc as usize & 15];
    }
    crc
}

/// Of everything behind the check sum.
fn crc_of(copy: &[AtomicU32]) -> u32 {
    !copy[NUMBER..]
        .iter()
        .fold(u32::MAX, |crc, word| crc_add(crc, word.load(Relaxed)))
}

/// The number of this copy, if it is whole.
fn number(copy: &[AtomicU32], mark: &Mark, length: usize) -> Option<u16> {
    let [head, low, high] = [NUMBER, MARK, MARK + 1].map(|at| copy[at].load(Relaxed));
    let whole = head as u16 as usize == length
        && [low, high] == [0, 1].map(|part| half(mark, part))
        && *mark != [0; 8]
        && copy[CRC].load(Relaxed) == crc_of(copy);
    whole.then_some((head >> 16) as u16)
}

/// The place of the newest whole copy, and its number.
fn newest(copies: [&[AtomicU32]; 2], mark: &Mark, length: usize) -> Option<(usize, u16)> {
    match copies.map(|copy| number(copy, mark, length)) {
        [Some(a), Some(b)] if (b.wrapping_sub(a) as i16) > 0 => Some((1, b)),
        [Some(a), _] => Some((0, a)),
        [None, Some(b)] => Some((1, b)),
        [None, None] => None,
    }
}

/// Fills `value` with the last one that this program wrote. `false` if there is none to trust, and then
/// `value` stays as it was. Nothing may write meanwhile.
///
/// # Panics
/// If a copy is not [`HEAD`] words longer than the value.
pub fn read(copies: [&[AtomicU32]; 2], mark: &Mark, value: &mut [u8]) -> bool {
    check(copies, value.len());
    let Some((place, _)) = newest(copies, mark, value.len()) else {
        return false;
    };
    for (bytes, word) in value.chunks_mut(4).zip(&copies[place][HEAD..]) {
        bytes.copy_from_slice(&word.load(Relaxed).to_le_bytes()[..bytes.len()]);
    }
    true
}

/// Replaces the value. Nothing may read or write meanwhile.
///
/// # Panics
/// As [`read`] does.
pub fn write(copies: [&[AtomicU32]; 2], mark: &Mark, value: &[u8]) {
    write_with(copies, mark, value, |to, word| {
        to.store(word, Relaxed);
        // A restart can come after each word, so they have to arrive in this order.
        compiler_fence(SeqCst);
    });
}

fn check(copies: [&[AtomicU32]; 2], length: usize) {
    let words = HEAD + length.div_ceil(4);
    assert!(copies.iter().all(|copy| copy.len() == words) && length <= u16::MAX as usize);
}

#[inline(always)]
fn write_with(
    copies: [&[AtomicU32]; 2],
    mark: &Mark,
    value: &[u8],
    mut store: impl FnMut(&AtomicU32, u32),
) {
    check(copies, value.len());
    let (place, number) =
        newest(copies, mark, value.len()).map_or((0, 0), |(place, number)| (1 - place, number));
    let copy = copies[place];
    // First of all, so that a half new copy is never taken for a whole one.
    store(&copy[MARK], !half(mark, 0));
    for (word, bytes) in copy[HEAD..].iter().zip(value.chunks(4)) {
        let bytes = core::array::from_fn(|i| bytes.get(i).copied().unwrap_or(0));
        store(word, u32::from_le_bytes(bytes));
    }
    let head = u32::from(number.wrapping_add(1)) << 16 | value.len() as u32;
    store(&copy[NUMBER], head);
    store(&copy[MARK + 1], half(mark, 1));
    // The check sum has the mark in it, which is not there yet.
    let start = [head, half(mark, 0), half(mark, 1)];
    let crc = start.into_iter().fold(u32::MAX, crc_add);
    let crc = copy[HEAD..]
        .iter()
        .fold(crc, |crc, word| crc_add(crc, word.load(Relaxed)));
    store(&copy[CRC], !crc);
    store(&copy[MARK], half(mark, 0));
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::*;

    const MINE: Mark = *b"program1";
    const OTHER: Mark = *b"program2";
    const LENGTH: usize = 10;
    const WORDS: usize = HEAD + 3;

    struct Memory([[AtomicU32; WORDS]; 2]);
    impl Memory {
        fn new(noise: u32) -> Self {
            Self([(); 2].map(|()| core::array::from_fn(|_| AtomicU32::new(noise))))
        }
        fn copies(&self) -> [&[AtomicU32]; 2] {
            [&self.0[0], &self.0[1]]
        }
        fn words(&self) -> Vec<u32> {
            self.0.iter().flatten().map(|w| w.load(Relaxed)).collect()
        }
        fn from(words: &[u32]) -> Self {
            let memory = Self::new(0);
            for (to, &word) in memory.0.iter().flatten().zip(words) {
                to.store(word, Relaxed);
            }
            memory
        }
        fn get(&self, mark: &Mark) -> Option<[u8; LENGTH]> {
            let mut value = [0; LENGTH];
            read(self.copies(), mark, &mut value).then_some(value)
        }
        fn set(&self, value: u8) {
            write(self.copies(), &MINE, &[value; LENGTH]);
        }
    }

    #[test]
    fn noise_and_other_programs_give_nothing() {
        for noise in [0, u32::MAX, 0x5555_5555, 0xDEAD_BEEF] {
            assert_eq!(Memory::new(noise).get(&MINE), None);
        }
        let memory = Memory::new(0);
        memory.set(1);
        assert_eq!(memory.get(&MINE), Some([1; LENGTH]));
        assert_eq!(memory.get(&OTHER), None);
        // Another length is another value.
        assert!(!read(memory.copies(), &MINE, &mut [0; LENGTH + 1]));
        // One that does not know its own mark trusts nothing, not even its own.
        write(memory.copies(), &[0; 8], &[2; LENGTH]);
        assert_eq!(memory.get(&[0; 8]), None);
    }

    #[test]
    fn the_last_value_counts_also_when_the_number_wraps() {
        let memory = Memory::new(0);
        for round in 0..70_000u32 {
            memory.set(round as u8);
            assert_eq!(memory.get(&MINE), Some([round as u8; LENGTH]), "{round}");
        }
    }

    /// Every single damaged byte is noticed. The value before is the answer then, or nothing if there was
    /// none.
    #[test]
    fn every_damaged_byte_is_noticed() {
        let memory = Memory::new(0);
        memory.set(1);
        let once = memory.words();
        memory.set(2);
        let twice = memory.words();
        for byte in 0..4 * 2 * WORDS {
            for wrong in 1..=255u32 {
                let damaged = |words: &[u32]| {
                    let mut words = words.to_vec();
                    words[byte / 4] ^= wrong << (8 * (byte % 4));
                    Memory::from(&words).get(&MINE)
                };
                let first_copy = byte < 4 * WORDS;
                let left = if first_copy { None } else { Some([1; LENGTH]) };
                assert_eq!(damaged(&once), left, "byte {byte}, {wrong}");
                let left = if first_copy { 2 } else { 1 };
                assert_eq!(damaged(&twice), Some([left; LENGTH]), "byte {byte}");
            }
        }
    }

    /// A restart after any word leaves the old value or the new one, and the next write works.
    #[test]
    fn a_restart_at_any_word_keeps_a_whole_value() {
        for written in 0..3u8 {
            let memory = Memory::new(0xDEAD_BEEF);
            for value in 1..=written {
                memory.set(value);
            }
            let before = memory.words();
            let old = (written > 0).then_some([written; LENGTH]);
            let mut done = false;
            for stop in 0..=WORDS + 1 {
                let memory = Memory::from(&before);
                let mut left = stop;
                write_with(memory.copies(), &MINE, &[9; LENGTH], |to, word| {
                    if left > 0 {
                        left -= 1;
                        to.store(word, Relaxed);
                    }
                });
                let after = memory.get(&MINE);
                done = after == Some([9; LENGTH]);
                assert!(done || after == old, "stopped after {stop}: {after:?}");
                assert!(
                    !done || stop == WORDS + 1,
                    "only the last word switches over"
                );
                memory.set(10);
                assert_eq!(memory.get(&MINE), Some([10; LENGTH]));
            }
            assert!(done);
        }
    }

    #[test]
    fn the_check_sum_is_the_common_one() {
        let crc = b"12345678"
            .chunks(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .fold(u32::MAX, crc_add);
        assert_eq!(!crc, 0x9AE0_DAAF);
    }
}
