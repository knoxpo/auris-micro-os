//! The real signature check.

use auris_signature::{PUBLIC_KEY_LEN, PublicKey};

use crate::{Signature, Verifier};

/// The public keys that may sign an update, each with the ID that a manifest names it by.
///
/// The list is part of the program, so only an update changes it. A key that is not a point on
/// the curve signs nothing, and an empty list refuses every update.
#[derive(Clone, Copy)]
pub struct Keys<'a>(pub &'a [(u32, [u8; PUBLIC_KEY_LEN])]);

impl Verifier for Keys<'_> {
    fn verify(&self, key: u32, message: &[u8], signature: &Signature) -> bool {
        self.0.iter().any(|(id, bytes)| {
            *id == key
                && PublicKey::from_bytes(bytes).is_some_and(|key| key.signed(message, signature))
        })
    }
}
