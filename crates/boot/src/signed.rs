//! Signed start: the bootloader starts only programs that are signed with one key. Only with the
//! feature `signed-start`.
//!
//! The port gives the key in [`Flash::start_key`], and does the mathematics. Without a key, every
//! whole program may start. This is not the secure boot of a chip: whoever can
//! replace the bootloader can leave this check out.
//!
//! A signed image is a program with these bytes behind it. The image record in flash covers all of
//! it, so updates and recovery carry them along without knowing them.
//!
//! | Bytes behind the program | Holds |
//! |---|---|
//! | 0 to 59 | The image record of the program alone |
//! | 60 to 63 | Zeros |
//! | 64 to 1279 | The signature of the SHA-256 of the 64 bytes before |

use sha2::{Digest, Sha256};

use crate::{Flash, IMAGE_RECORD_LEN, ImageRecord, hash_flash};

/// The part that is signed.
pub const STATEMENT_LEN: usize = 64;
/// As Secure Boot v2 of the ESP32 has it, with an RSA-3072 key.
pub const SIGNATURE_LEN: usize = 1216;
/// How much longer a program gets.
pub const SIGNED_BY: usize = STATEMENT_LEN + SIGNATURE_LEN;

/// On a word boundary, as code in a ROM may need it.
#[repr(C, align(4))]
pub struct Signature(pub [u8; SIGNATURE_LEN]);

/// The key that a port was built with, and how it checks a signature.
pub trait StartKey {
    /// Whether this is a signature of `hash`, which is a SHA-256, with this key.
    fn signed(&mut self, hash: &[u8; 32], signature: &Signature) -> bool;
    /// Hears that the program at `offset` may not start, to tell people.
    fn refused(&mut self, _offset: u32) {}
}

/// What is signed: which program it is, for which target, and its version.
pub fn statement(program: &ImageRecord) -> [u8; STATEMENT_LEN] {
    let mut bytes = [0; STATEMENT_LEN];
    bytes[..IMAGE_RECORD_LEN].copy_from_slice(&program.to_bytes());
    bytes
}

/// The SHA-256 that a program has to have, and its length. None if the image is not signed.
fn program_in<F: Flash>(
    flash: &mut F,
    start: u32,
    image: &ImageRecord,
) -> Result<Option<([u8; 32], u32)>, F::Error> {
    let Some(length) = image.length.checked_sub(SIGNED_BY as u32) else {
        return Ok(None);
    };
    let mut bytes = [0; STATEMENT_LEN];
    let mut signature = Signature([0; SIGNATURE_LEN]);
    flash.read(start + length, &mut bytes)?;
    flash.read(start + length + STATEMENT_LEN as u32, &mut signature.0)?;
    let hash = Sha256::digest(bytes).into();
    // The signature first, so that nothing unsigned is taken for true.
    let signed = |key: &mut dyn StartKey| key.signed(&hash, &signature);
    if !flash.start_key().is_some_and(signed) {
        return Ok(None);
    }
    let record = bytes.first_chunk().and_then(ImageRecord::from_bytes);
    let fits = |program: &ImageRecord| {
        (program.target, program.length, program.version) == (image.target, length, image.version)
    };
    Ok(record.filter(fits).map(|program| (program.sha256, length)))
}

/// Whether the image has a signature that signed start accepts, or needs none. Whether the program
/// is still the signed one is not checked here.
pub(crate) fn is_signed<F: Flash>(
    flash: &mut F,
    start: u32,
    image: &ImageRecord,
) -> Result<bool, F::Error> {
    Ok(flash.start_key().is_none() || program_in(flash, start, image)?.is_some())
}

/// Adds the whole image at `start` to `hash`, and says whether signed start lets it start. The
/// program is read only once, because that takes long.
pub(crate) fn hash_image<F: Flash>(
    flash: &mut F,
    start: u32,
    image: &ImageRecord,
    hash: &mut Sha256,
) -> Result<bool, F::Error> {
    if flash.start_key().is_none() {
        hash_flash(flash, start, image.length, hash)?;
        return Ok(true);
    }
    if let Some((expected, length)) = program_in(flash, start, image)? {
        hash_flash(flash, start, length, hash)?;
        if <[u8; 32]>::from(hash.clone().finalize()) == expected {
            hash_flash(flash, start + length, SIGNED_BY as u32, hash)?;
            return Ok(true);
        }
    }
    if let Some(key) = flash.start_key() {
        key.refused(start);
    }
    Ok(false)
}
