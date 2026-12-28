//! Checks who made an update.
//!
//! The owner of a product signs with a private key that never leaves their computer. The device
//! holds only the public key, which can check a signature but not make one. The method is ECDSA
//! with P-256 and SHA-256. The mathematics is in the `p256` and `ecdsa` packages of RustCrypto,
//! not here.
#![no_std]
#![forbid(unsafe_code)]

use p256::ecdsa::{Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use sha2::{Digest, Sha256};

/// A public key as SEC1 writes it: 4, then X and Y with the highest byte first.
pub const PUBLIC_KEY_LEN: usize = 65;
/// R, then S, each with the highest byte first.
pub const SIGNATURE_LEN: usize = 64;

/// A public key that was checked to be a point on the curve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey(VerifyingKey);

impl PublicKey {
    /// `None` if these bytes are not a public key.
    pub fn from_bytes(bytes: &[u8; PUBLIC_KEY_LEN]) -> Option<Self> {
        VerifyingKey::from_sec1_bytes(bytes).ok().map(Self)
    }

    /// Whether the owner of this key signed exactly this message.
    ///
    /// A second valid signature can be made from the first one without the private key. So never
    /// use a signature to tell two messages apart.
    #[must_use]
    pub fn signed(&self, message: &[u8], signature: &[u8; SIGNATURE_LEN]) -> bool {
        let digest: [u8; 32] = Sha256::digest(message).into();
        Signature::from_slice(signature)
            .is_ok_and(|signature| self.0.verify_prehash(&digest, &signature).is_ok())
    }
}

#[cfg(test)]
mod tests;
