//! What a right proof gives: a role, and the keys that seal the messages after it.

use auris_pairing::{ConnectionKeys, KnownProof, Paired};
use zeroize::Zeroize;

use crate::auris::Role;

/// The bytes of a key. A proof gives 32 for each direction, and AES-128 takes the first 16 of them.
const KEY: usize = 16;

/// Shows that the phone at the other end has proved who it is, and holds the two keys of its connection.
/// **Only a right proof fills one**: that of the label code, or of the key that a phone got from it. Both are in
/// `auris-pairing`, and no outside expert has reviewed them.
///
/// Make an empty one, leave it in its place, and hand it on by reference. A move would leave a copy of the keys
/// behind that nothing clears. [`Connection::proved`](crate::Connection::proved) empties it.
///
/// ```compile_fail,E0451
/// use auris_protocol::{Verified, auris::Role};
/// let verified = Verified { role: Role::Owner, from_app: [1; 16], from_device: [2; 16] };
/// ```
pub struct Verified {
    pub(crate) role: Role,
    pub(crate) from_app: [u8; KEY],
    pub(crate) from_device: [u8; KEY],
}

impl Verified {
    /// Nobody has proved anything.
    pub const fn nobody() -> Self {
        Self {
            role: Role::None,
            from_app: [0; KEY],
            from_device: [0; KEY],
        }
    }

    /// The phone has proved the label code. `keys` are those that `Pairing::finish` gave with this `Paired`, and are
    /// `None` afterwards.
    pub fn by_code(&mut self, paired: &Paired, keys: &mut Option<ConnectionKeys>) {
        self.clear();
        if let Some(keys) = keys {
            self.fill(paired.role(), keys.to_device(), keys.to_app());
        }
        *keys = None;
    }

    /// The phone has shown its key. `proof` is over afterwards, and holds no key any more.
    pub fn by_key(&mut self, proof: &mut KnownProof) {
        self.clear();
        if let Some(proved) = proof.proved() {
            self.fill(proved.role(), proved.to_device(), proved.to_app());
        }
        proof.end();
    }

    fn fill(&mut self, role: auris_pairing::Role, from_app: &[u8; 32], from_device: &[u8; 32]) {
        self.role = match role {
            auris_pairing::Role::User => Role::User,
            auris_pairing::Role::Owner => Role::Owner,
        };
        self.from_app.copy_from_slice(&from_app[..KEY]);
        self.from_device.copy_from_slice(&from_device[..KEY]);
    }

    /// Takes over what is in `other`, and clears that. It leaves no other copy.
    pub fn take(&mut self, other: &mut Self) {
        self.role = other.role;
        self.from_app.copy_from_slice(&other.from_app);
        self.from_device.copy_from_slice(&other.from_device);
        other.clear();
    }

    /// Clears the keys in the place where they are.
    pub fn clear(&mut self) {
        self.role = Role::None;
        self.from_app.zeroize();
        self.from_device.zeroize();
    }
}

impl Drop for Verified {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Without the keys, so that they never get into a log.
impl core::fmt::Debug for Verified {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "Verified({:?})", self.role)
    }
}
