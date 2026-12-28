//! Splits a write into many small ones, so that an end in between leaves it half done.

/// The next small write: which word of `data`, counted in bytes, and what to store there so that flash holds
/// one more of its zeros. `number` counts from 0. `None` if there are not so many.
///
/// A word that has all its zeros is not touched again, and the ones after it still hold ones.
pub fn step(data: &[u8], mut number: u32) -> Option<(u32, [u8; 4])> {
    // Bit by bit and without a count of ones, because the bootloader has no room for more.
    let mut at = 0;
    for bytes in data.as_chunks().0 {
        let word = u32::from_le_bytes(*bytes);
        let mut stored = !0u32;
        for bit in 0..32 {
            if word >> bit & 1 == 0 {
                stored ^= 1 << bit;
                if number == 0 {
                    return Some((at, stored.to_le_bytes()));
                }
                number -= 1;
            }
        }
        at += 4;
    }
    None
}

/// How many small writes store all of `data`.
pub fn steps(data: &[u8]) -> u32 {
    let mut number = 0;
    while step(data, number).is_some() {
        number += 1;
    }
    number
}
