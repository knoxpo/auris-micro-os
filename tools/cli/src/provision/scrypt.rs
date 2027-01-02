//! `scrypt` of RFC 7914, for the one use in `label_record`. It is slow on purpose. It clears its buffers, but not what the
//! compiler copied elsewhere on the stack, and not the states of SHA-256.
//! **No outside expert has reviewed it.** The tests compare it with the values of the RFC and with a second version.

use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

/// Fills `output`. The cost is the exponent of N, then r and p, as in the record of a label code.
pub fn scrypt(password: &[u8], salt: &[u8], [exponent, r, p]: [u8; 3], output: &mut [u8]) {
    let (n, words) = (1usize << exponent, 32 * usize::from(r));
    let mut blocks = Zeroizing::new(vec![0; 4 * words * usize::from(p)]);
    pbkdf2(password, salt, &mut blocks);
    let mut table = Zeroizing::new(vec![0; n * words]);
    let mut block = Zeroizing::new(vec![0; words]);
    let mut spare = Zeroizing::new(vec![0; words]);
    for bytes in blocks.chunks_mut(4 * words) {
        for (word, bytes) in block.iter_mut().zip(bytes.as_chunks().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        for row in table.chunks_mut(words) {
            row.copy_from_slice(&block);
            mix(&mut block, &mut spare);
        }
        for _ in 0..n {
            // N is a power of 2 and below 2^32, so the lowest word is enough.
            let row = block[words - 16] as usize % n * words;
            xor(&mut block, &table[row..][..words]);
            mix(&mut block, &mut spare);
        }
        for (bytes, word) in bytes.chunks_mut(4).zip(block.iter()) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
    }
    pbkdf2(password, &blocks, output);
}

/// PBKDF2 with HMAC-SHA-256 and one round, which is all that `scrypt` needs.
fn pbkdf2(password: &[u8], salt: &[u8], output: &mut [u8]) {
    for (number, part) in (1u32..).zip(output.chunks_mut(32)) {
        let mut full: [u8; 32] = hmac(password, &[salt, &number.to_be_bytes()]);
        part.copy_from_slice(&full[..part.len()]);
        full.zeroize();
    }
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    assert!(key.len() <= 64, "a longer key has to be hashed first");
    let begin = |pad: u8| {
        // The pad is public, so what is left of this would give the key.
        let mut block = Zeroizing::new([pad; 64]);
        block.iter_mut().zip(key).for_each(|(to, from)| *to ^= from);
        Sha256::new_with_prefix(block.as_slice())
    };
    let mut inner = begin(0x36);
    parts.iter().for_each(|part| inner.update(part));
    begin(0x5C).chain_update(inner.finalize()).finalize().into()
}

fn xor(to: &mut [u32], from: &[u32]) {
    to.iter_mut().zip(from).for_each(|(to, from)| *to ^= from);
}

/// scryptBlockMix. `spare` is as long as the block.
fn mix(block: &mut [u32], spare: &mut [u32]) {
    let half = block.len() / 2;
    let mut last = Zeroizing::new([0; 16]);
    last.copy_from_slice(&block[block.len() - 16..]);
    for (number, part) in block.chunks(16).enumerate() {
        xor(&mut *last, part);
        salsa(&mut last);
        // The even ones come first, then the odd ones.
        let at = number / 2 * 16 + number % 2 * half;
        spare[at..][..16].copy_from_slice(&*last);
    }
    block.copy_from_slice(spare);
}

/// Salsa20/8.
fn salsa(block: &mut [u32; 16]) {
    let mut x = Zeroizing::new(*block);
    let mut quarter = |a: usize, b: usize, c: usize, d: usize| {
        x[b] ^= x[a].wrapping_add(x[d]).rotate_left(7);
        x[c] ^= x[b].wrapping_add(x[a]).rotate_left(9);
        x[d] ^= x[c].wrapping_add(x[b]).rotate_left(13);
        x[a] ^= x[d].wrapping_add(x[c]).rotate_left(18);
    };
    for _ in 0..4 {
        quarter(0, 4, 8, 12);
        quarter(5, 9, 13, 1);
        quarter(10, 14, 2, 6);
        quarter(15, 3, 7, 11);
        quarter(0, 1, 2, 3);
        quarter(5, 6, 7, 4);
        quarter(10, 11, 8, 9);
        quarter(15, 12, 13, 14);
    }
    for (word, x) in block.iter_mut().zip(x.iter()) {
        *word = word.wrapping_add(*x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Section 12 of RFC 7914, without the last one, which needs 1 GiB.
    #[test]
    fn it_gives_the_values_of_the_rfc() {
        for (password, salt, cost, expected) in [
            (
                "",
                "",
                [4, 1, 1],
                "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906",
            ),
            (
                "password",
                "NaCl",
                [10, 8, 16],
                "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b3731622eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640",
            ),
            (
                "pleaseletmein",
                "SodiumChloride",
                [14, 8, 1],
                "7023bdcb3afd7348461c06cd81fd38ebfda8fbba904f8e3ea9b543f6545da1f2d5432955613f0fcf62d49705242a9af9e61e85dc0d651e40dfcf017b45575887",
            ),
        ] {
            let mut output = [0; 64];
            scrypt(password.as_bytes(), salt.as_bytes(), cost, &mut output);
            let hex: String = output.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, expected);
        }
    }
}
