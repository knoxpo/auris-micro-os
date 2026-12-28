//! The key of signed start, and its check with the RSA of the chip. Only the bootloader has the
//! feature `signed-start`. `auris_boot` says what is signed.
//!
//! The mathematics and the format of the signature are those of Secure Boot v2, in the ROM of
//! revision 3. No fuse is read for the key or written: the key is a part of the bootloader.

use core::fmt::Write;

use auris_boot::{SIGNATURE_LEN, Signature, StartKey};

use crate::{LAYOUT, console::Console, flash::RomFlash, reset};

/// `ets_secure_boot_verify_signature` in the ROM of revision 3. Older chips have something else
/// there.
const ROM_VERIFY: usize = 0x4006_543C;
/// What it returns for a good signature. Everything else is a refusal.
const GOOD: u32 = 0x3A5A_5AA5;

/// The signatures, the SHA-256 that is signed, the SHA-256 of the key that may sign, and room for
/// the SHA-256 that it finds in the signature.
type RomVerify =
    unsafe extern "C" fn(*const Signatures, *const Words, *const Words, *mut Words) -> u32;

/// The ROM takes a whole sector with up to three signatures. If one is not good, it looks at the
/// next. Ours is the first, and the rest stays zero, which is no signature.
#[repr(C, align(4))]
struct Signatures {
    ours: Signature,
    rest: [u8; 4096 - SIGNATURE_LEN],
}

/// Not on the stack, which is that of the ROM.
static mut SIGNATURES: Signatures = Signatures {
    ours: Signature([0; SIGNATURE_LEN]),
    rest: [0; 4096 - SIGNATURE_LEN],
};

#[repr(C, align(4))]
struct Words([u8; 32]);

/// `boot.x` puts it behind the bootloader's number, where `image::start_key` looks.
#[repr(C, align(4))]
struct Mark {
    magic: [u8; 8],
    key: Words,
}

#[used]
#[unsafe(link_section = ".auris.start_key")]
static MARK: Mark = Mark {
    magic: *crate::image::START_KEY_MAGIC,
    key: Words(from_hex(env!("AURIS_START_KEY").as_bytes())),
};

/// `auris build` gives the SHA-256 of the key as 64 hexadecimal digits.
const fn from_hex(text: &[u8]) -> [u8; 32] {
    const fn digit(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("AURIS_START_KEY has something else than hexadecimal digits"),
        }
    }
    assert!(text.len() == 64, "AURIS_START_KEY has 64 digits");
    let mut bytes = [0; 32];
    let mut i = 0;
    while i < 32 {
        bytes[i] = digit(text[2 * i]) << 4 | digit(text[2 * i + 1]);
        i += 1;
    }
    bytes
}

/// Tells people that it is on, and for which key.
pub fn show() {
    let [a, b, c, d, ..] = MARK.key.0;
    let id = u32::from_be_bytes([a, b, c, d]);
    let _ = writeln!(Console, "signed start is on, key {id:08x}");
}

impl StartKey for RomFlash {
    fn signed(&mut self, hash: &[u8; 32], signature: &Signature) -> bool {
        if reset::revision().0 != 3 {
            return false;
        }
        let (hash, mut found) = (Words(*hash), Words([0; 32]));
        // SAFETY: the entry point of this function in the ROM of revision 3, checked above.
        let verify = unsafe { core::mem::transmute::<usize, RomVerify>(ROM_VERIFY) };
        let signatures = &raw mut SIGNATURES;
        // SAFETY: only the bootloader has this code, on one core and without interrupts, so nothing
        // else uses the static. All four are aligned and as long as the ROM needs them. It uses the
        // chip's RSA and SHA, which nothing else in the bootloader does.
        unsafe {
            (*signatures).ours.0 = signature.0;
            verify(signatures, &hash, &MARK.key, &mut found) == GOOD
        }
    }

    fn refused(&mut self, offset: u32) {
        let slot = if offset == LAYOUT.slot_a { 'A' } else { 'B' };
        let _ = writeln!(
            Console,
            "slot {slot}: not signed with this key, or changed since"
        );
    }
}
