//! What both proofs need to handle secrets: a comparison, HMAC, and a clean stack. **No outside expert has reviewed
//! this.**

use core::hint::black_box;

use sha2::{Digest, Sha256};
use zeroize::Zeroize;

/// Whether both sides of each pair are the same. It runs the same instructions whatever the bytes are, so the time
/// does not say how many were right. Only the lengths change it, and they are no secret.
///
/// The package `subtle` promises that too, but on the ESP32 the compiler makes one branch for each byte out of it.
/// Here [`black_box`] hides the sum of all differences from the compiler after each byte, so that it cannot know that
/// the rest does not matter any more. The compiler gives no promise for that. So `pairing-test` counts the
/// instructions for wrong bytes in each place and in each number, for both proofs.
#[inline(never)]
pub(crate) fn are_same(pairs: &[(&[u8], &[u8])]) -> bool {
    let mut differ = 0;
    for (a, b) in pairs {
        if a.len() != b.len() {
            return false;
        }
        for (a, b) in a.iter().zip(*b) {
            differ = black_box(differ | u32::from(a ^ b));
        }
    }
    // Only 0 has the highest bit after this. So there is no branch here either.
    differ.wrapping_sub(1) >> 31 != 0
}

/// HMAC-SHA-256 of RFC 2104, for keys up to 64 bytes. The parts follow each other without anything between them.
pub(crate) fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let begin = |pad: u8| {
        let block: [u8; 64] = core::array::from_fn(|n| key.get(n).unwrap_or(&0) ^ pad);
        Sha256::new_with_prefix(block)
    };
    let mut inner = begin(0x36);
    parts.iter().for_each(|part| inner.update(part));
    begin(0x5C).chain_update(inner.finalize()).finalize().into()
}

/// More stack than anything needs that runs in [`apart`], with the registers of an interrupted thread. On the ESP32
/// that is 4,120 bytes at most. `pairing-test` in the emulator checks that nothing is left.
const USED_STACK: usize = 5 * 1024;

/// Runs `work` in a frame of its own, and then clears the stack that it used. So no secret stays there, also if it
/// fails. What it returns must not be secret. Its unused bytes count too, such as those of most kinds of [`crate::Refusal`]:
/// they have what was in that place before.
pub(crate) fn apart<R>(work: impl FnOnce() -> R) -> R {
    #[inline(never)]
    fn call<R>(work: impl FnOnce() -> R) -> R {
        work()
    }
    /// `clear` cannot clear the first bytes of its own frame, 44 on the ESP32. The processor puts registers of a
    /// function there, so a word of a key stayed. This keeps `work` below them.
    #[inline(never)]
    fn lower<R>(work: impl FnOnce() -> R) -> R {
        let space = [0u32; 16];
        black_box(&space);
        let result = call(work);
        black_box(&space);
        result
    }
    #[inline(never)]
    fn clear() {
        let mut stack = [0u32; USED_STACK / 4];
        stack.zeroize();
        black_box(&stack);
    }
    let result = lower(work);
    clear();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_equal_bytes_are_the_same() {
        let a = [0x5A; 32];
        assert!(are_same(&[(&a, &a)]) && are_same(&[(&a, &a), (&[1], &[1])]));
        for bit in 0..256 {
            let mut b = a;
            b[bit / 8] ^= 1 << (bit % 8);
            assert!(!are_same(&[(&a, &b)]));
            assert!(!are_same(&[(&a, &b), (&a, &a)]) && !are_same(&[(&a, &a), (&b, &a)]));
        }
        // Differences do not cancel each other, and all bytes together are not too much.
        assert!(!are_same(&[(&[1, 1], &[0, 0])]) && !are_same(&[(&[0xFF; 99], &[0; 99])]));
        assert!(!are_same(&[(&a, &a[1..])]) && !are_same(&[(&a[1..], &a)]));
        assert!(!are_same(&[(&a, &a), (&a, &[])]));
    }
}
