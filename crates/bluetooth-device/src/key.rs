//! The key of a phone, as a program stores it.

use core::{fmt, ops::Range};

use trouble_host::prelude::*;
use zeroize::Zeroize;

/// What a device keeps of a phone, so that the phone can come back without pairing: its real address, the
/// key that tells its changing addresses, and the key that encrypts a connection. The two keys are secret.
/// Also which layout of the values it knows, so that a device can tell it about a new one.
///
/// Store them where nothing else reads them, and never print them.
///
/// It fits into `bond` of the package `auris-pairing`.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; Key::SIZE]);

/// The first byte, so that a later version can have another format, and empty bytes are no key.
const FORMAT: u8 = 1;
const SECRET: Range<usize> = 24..40;
const LAYOUT: Range<usize> = SECRET.end..Key::SIZE;

/// The first bytes of the hash of a layout. With one more, the record of a phone would take 16 bytes more in flash.
/// All zero stands for a phone that does not want to hear of a change.
pub(crate) type Layout = [u8; 7];

impl Key {
    /// How many bytes a stored key has.
    pub const SIZE: usize = 47;

    /// `None` if a device could not recognise the phone, because it has not told its real address.
    pub(crate) fn new(identity: &Identity, secret: [u8; 16]) -> Option<Self> {
        let mut bytes = [0; Self::SIZE];
        bytes[0] = FORMAT;
        // In some events, the controller has other numbers for the same two kinds.
        bytes[1] = identity.addr.kind.as_raw() & 1;
        bytes[2..8].copy_from_slice(identity.addr.addr.raw());
        let resolving_key = identity.irk.map(IdentityResolvingKey::to_le_bytes);
        bytes[8..24].copy_from_slice(&resolving_key.unwrap_or_default());
        bytes[SECRET].copy_from_slice(&secret);
        Self::from_bytes(&bytes)
    }

    /// The layout that the phone knew when this was stored.
    pub(crate) fn layout(&self) -> Layout {
        let mut layout = Layout::default();
        layout.copy_from_slice(&self.0[LAYOUT]);
        layout
    }

    pub(crate) fn with_layout(mut self, layout: Layout) -> Self {
        self.0[LAYOUT].copy_from_slice(&layout);
        self
    }

    /// `None` if this is no key, for example because all bytes are zero.
    pub fn from_bytes(bytes: &[u8; Self::SIZE]) -> Option<Self> {
        let [format, kind, address @ ..] = bytes;
        // A random address that stays has two bits set. Any other changes, and says nothing later.
        let stays = *kind == 0 || *kind == 1 && address[5] >> 6 == 3;
        (*format == FORMAT && stays).then(|| Self(*bytes))
    }

    /// The bytes to store. They are secret: who has them can come in as this phone.
    pub fn to_bytes(&self) -> [u8; Self::SIZE] {
        self.0
    }

    /// Whether both are the same keys of the same phone. The layout that it knows may differ.
    pub fn is_same_phone(&self, other: &Self) -> bool {
        self.0[..LAYOUT.start] == other.0[..LAYOUT.start]
    }

    pub(crate) fn identity(&self) -> Identity {
        let [_, kind, rest @ ..] = &self.0;
        let part = |from: usize| core::array::from_fn(|n| rest[from + n]);
        identity(*kind != 0, core::array::from_fn(|n| rest[n]), part(6))
    }

    pub(crate) fn secret(&self) -> [u8; 16] {
        core::array::from_fn(|n| self.0[24 + n])
    }

    pub(crate) fn bond(&self) -> BondInformation {
        let secret = LongTermKey::from_le_bytes(self.secret());
        // The device has neither a display nor keys, so no pairing gives more than this level.
        BondInformation::new(self.identity(), secret, SecurityLevel::Encrypted, true)
    }
}

/// Clears the place where it was, so that a removed phone does not stay in memory. A move still leaves a copy.
impl Drop for Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Without what is in it, so that a key never gets into a log.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Key")
    }
}

pub(crate) fn identity(is_random: bool, address: [u8; 6], resolving_key: [u8; 16]) -> Identity {
    let kind = if is_random {
        AddrKind::RANDOM
    } else {
        AddrKind::PUBLIC
    };
    Identity {
        addr: Address::new(kind, BdAddr::new(address)),
        irk: IdentityResolvingKey::from_le_bytes(resolving_key),
    }
}

/// Why there is no key to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoKey {
    /// The phone has not paired, and has not come back with a stored key.
    NotPaired,
    /// The device could not recognise the phone with it, because the phone does not want to be remembered, or
    /// does not tell its real address. Or all places are taken.
    NotKept,
    /// The device knows a phone with this address already, and this one did not use its key. It may be the same one,
    /// which has forgotten the device, or another one that claims the address.
    Taken {
        /// The place of the phone that is known.
        place: usize,
        /// The new key. **It does not say that this is the known phone.** Store it in place of the old one only if the
        /// phone has proved that in another way, as with the module `connect`. Otherwise the program has to forget the
        /// known one first. `None` if it could not be stored, and always before [`Device::take_new_keys`].
        ///
        /// [`Device::take_new_keys`]: crate::Device::take_new_keys
        key: Option<Key>,
    },
}
