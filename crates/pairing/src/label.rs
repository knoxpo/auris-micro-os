//! What is made once for each device, on a computer: its ID, and the code on its label.
//!
//! The device never gets the code. So it is not in this package's records, and only the label may
//! show it.

use core::fmt;

use zeroize::Zeroize;

/// `A` to `Z` and `2` to `9`, without `O` and `I`.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// In front of the code in the QR code: what it is, and the version of this text.
const QR: &[u8; 8] = b"AURIS:1:";

/// The random ID of a device. It says nothing about its serial number, its address or its code.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DeviceId([u8; 16]);

impl DeviceId {
    /// Wants the random numbers of the operating system. `None` for all zeros, which is what a random
    /// generator leaves that failed.
    pub fn from_random(random: [u8; 16]) -> Option<Self> {
        (random != [0; 16]).then_some(Self(random))
    }

    pub fn bytes(&self) -> [u8; 16] {
        self.0
    }
}

/// The ID gets into no log in full.
impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "DeviceId({:02x}..)", self.0[0])
    }
}

/// The code on the label, 40 random bits as 8 characters. Never print it anywhere else.
#[derive(Clone, PartialEq, Eq)]
pub struct LabelCode([u8; 8]);

impl LabelCode {
    /// As [`DeviceId::from_random`], with random numbers of its own. The first character has the
    /// highest 5 bits of the first byte.
    pub fn from_random(random: [u8; 5]) -> Option<Self> {
        let [a, b, c, d, e] = random;
        let bits = u64::from_be_bytes([0, 0, 0, a, b, c, d, e]);
        let code = core::array::from_fn(|n| ALPHABET[(bits >> (35 - 5 * n) & 31) as usize]);
        (bits != 0).then_some(Self(code))
    }

    /// The characters without the hyphen, from which the proof is made.
    pub fn characters(&self) -> &[u8; 8] {
        &self.0
    }

    /// For people, such as `K7RM-4XPC`.
    pub fn text(&self) -> [u8; 9] {
        let [a, b, c, d, e, f, g, h] = self.0;
        [a, b, c, d, b'-', e, f, g, h]
    }

    /// The text of the QR code, such as `AURIS:1:K7RM4XPC`. It fits into the smallest one.
    pub fn qr(&self) -> [u8; 16] {
        let mut text = [0; 16];
        text[..8].copy_from_slice(QR);
        text[8..].copy_from_slice(&self.0);
        text
    }
}

impl Drop for LabelCode {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for LabelCode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("LabelCode(secret)")
    }
}
