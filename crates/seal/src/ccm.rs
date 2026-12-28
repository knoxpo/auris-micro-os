//! AES-CCM of NIST SP 800-38C and RFC 3610, only with AES-128 and a nonce of 13 bytes. The tag has 16
//! bytes. Only tests take another length, for the published values. **No outside expert has reviewed it.**

use core::hint::black_box;

use aes::{Aes128, Block, cipher::BlockEncrypt};
use zeroize::Zeroize;

/// More than this would need another form of the length. No message has any extra bytes.
const EXTRA_MAX: usize = 0xFEFF;

/// Encrypts `text` in place and gives its tag. `extra` is only protected against changes. `None` if one of
/// them is too long, and then nothing is changed.
///
/// A nonce must never be used twice with one key.
pub fn seal<const TAG: usize>(
    aes: &Aes128,
    nonce: &[u8; 13],
    extra: &[u8],
    text: &mut [u8],
) -> Option<[u8; TAG]> {
    run(aes, nonce, extra, text, false)
}

/// Decrypts `text` in place, and says whether it was sealed with this key, nonce, `extra` and tag. If not,
/// `text` holds only zeros after that.
#[must_use]
pub fn open<const TAG: usize>(
    aes: &Aes128,
    nonce: &[u8; 13],
    extra: &[u8],
    text: &mut [u8],
    tag: &[u8; TAG],
) -> bool {
    let right = run::<TAG>(aes, nonce, extra, text, true).is_some_and(|mut full| {
        // All bytes go into one number first, so the time does not say how many were right. The package
        // `subtle` 2.6.1 becomes a branch for each byte on the ESP32.
        let wrong = full.iter().zip(tag).fold(0, |all, (a, b)| all | (a ^ b));
        full.zeroize();
        black_box(wrong) == 0
    });
    if !right {
        text.zeroize();
    }
    right
}

/// The sum over all blocks so far, and the bytes that hide the next block of the text. AES works on two
/// blocks at once, so both are made in one go.
struct State<'a> {
    aes: &'a Aes128,
    nonce: &'a [u8; 13],
    two: [Block; 2],
}

impl State<'_> {
    /// Takes up to 16 bytes into the sum, and makes the bytes that hide block `next`.
    fn add(&mut self, part: &[u8], next: u16) {
        for (sum, byte) in self.two[0].iter_mut().zip(part) {
            *sum ^= byte;
        }
        self.two[1][0] = 1;
        self.two[1][1..14].copy_from_slice(self.nonce);
        self.two[1][14..].copy_from_slice(&next.to_be_bytes());
        self.aes.encrypt_blocks(&mut self.two);
    }
}

fn run<const TAG: usize>(
    aes: &Aes128,
    nonce: &[u8; 13],
    extra: &[u8],
    text: &mut [u8],
    opens: bool,
) -> Option<[u8; TAG]> {
    let length = u16::try_from(text.len()).ok()?;
    if extra.len() > EXTRA_MAX {
        return None;
    }
    let mut state = State {
        aes,
        nonce,
        two: Default::default(),
    };
    // Block 0 hides the tag, so it comes last.
    let first = u16::from(length > 0);
    let mut start = [0; 16];
    // Whether there are extra bytes, the length of the tag, and that the length of the text has 2 bytes.
    start[0] = if extra.is_empty() { 0 } else { 0x40 } + 8 * ((TAG - 2) / 2) as u8 + 1;
    start[1..14].copy_from_slice(nonce);
    start[14..].copy_from_slice(&length.to_be_bytes());
    state.add(&start, first);
    if !extra.is_empty() {
        let (head, rest) = extra.split_at(extra.len().min(14));
        let mut start = [0; 16];
        start[..2].copy_from_slice(&(extra.len() as u16).to_be_bytes());
        start[2..][..head.len()].copy_from_slice(head);
        state.add(&start, first);
        rest.chunks(16).for_each(|part| state.add(part, first));
    }
    let mut plain = [0; 16];
    let last = text.len().div_ceil(16);
    for (part, i) in text.chunks_mut(16).zip(1..) {
        let plain = &mut plain[..part.len()];
        plain.copy_from_slice(part);
        for (byte, mask) in part.iter_mut().zip(&state.two[1]) {
            *byte ^= mask;
        }
        if opens {
            plain.copy_from_slice(part);
        }
        state.add(plain, if usize::from(i) == last { 0 } else { i + 1 });
    }
    plain.zeroize();
    let tag = core::array::from_fn(|i| state.two[0][i] ^ state.two[1][i]);
    for block in &mut state.two {
        block.as_mut_slice().zeroize();
    }
    Some(tag)
}
