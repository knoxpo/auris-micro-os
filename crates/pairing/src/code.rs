//! The proof of the label code: what the device stores for it, the bytes of its messages, and the keys that
//! come out of it. The calculation is in `spake.rs`, and the rules about tries and times are in [`crate::Pairing`].
//!
//! **No outside expert has reviewed this.** "The proof of the label code" in proposals/connect-pairing.md has
//! the exact bytes.

use core::fmt;

use sha2::Sha256;
use zeroize::Zeroize;

use crate::{
    DeviceId, PhoneId,
    spake::{POINT, RECORD, derive, is_record, transcript},
};

/// The first byte of the first message of the app, and of the answer to it.
pub const CODE_BEGIN: u8 = 0x00;
/// The first byte of the message with the share of the app, and of the answer to it.
pub const CODE_SHARE: u8 = 0x01;
/// The first byte of the last message of the app.
pub const CODE_CONFIRM: u8 = 0x02;

/// The bytes of a [`CodeRecord`].
pub const CODE_RECORD: usize = 1 + COST + SALT + RECORD;
const VERSION: u8 = 1;
const COST: usize = 3;
const SALT: usize = 16;

/// The proof in the first `Continue`: [`CODE_BEGIN`], cost, salt.
pub const CODE_FIRST_ANSWER: usize = 1 + COST + SALT;
/// The proof in the second `Continue`: [`CODE_SHARE`], shareV, confirmV, device ID.
pub const CODE_ANSWER: usize = 1 + POINT + 32 + 16;

/// What each value is for. No name is the start of another one, because each ends with a zero byte.
const CONTEXT: &[u8] = b"auris label code 1: context\0";
const PHONE_ID: &[u8] = b"auris label code 1: phone id\0";
const PHONE_KEY: &[u8] = b"auris label code 1: phone key\0";
const TO_APP: &[u8] = b"auris label code 1: key from auris device\0";
const TO_DEVICE: &[u8] = b"auris label code 1: key from auris app\0";

/// What the device has in its factory data to check the label code: a version, the cost of the password hash
/// (3 bytes), the salt (16), and `w0`, `L`, `w0*M` and `w0*N` of SPAKE2+. **The device never has the code.** But who
/// reads these bytes can try codes on a computer, so never print them.
///
/// It only borrows the bytes, so that there is no copy that nobody clears.
#[derive(Clone, Copy)]
pub struct CodeRecord<'a>(&'a [u8; CODE_RECORD]);

impl<'a> CodeRecord<'a> {
    /// `None` for another version, and if no proof can be calculated with these bytes. The checksum that shows
    /// damage belongs to the factory data: [`crate::read_factory_data`].
    pub fn new(bytes: &'a [u8; CODE_RECORD]) -> Option<Self> {
        let record = Self(bytes);
        (bytes[0] == VERSION && is_record(record.secrets())).then_some(record)
    }

    pub(crate) fn secrets(&self) -> &'a [u8; RECORD] {
        self.0.last_chunk().expect("it is longer")
    }

    fn cost_and_salt(&self) -> &'a [u8] {
        &self.0[1..][..COST + SALT]
    }

    /// The answer to [`CODE_BEGIN`]. It is the same for everyone, and no try is counted for it. Ask
    /// [`crate::Pairing::check`] first whether the phone may go on.
    pub fn first_answer(&self) -> [u8; CODE_FIRST_ANSWER] {
        let mut answer = [CODE_BEGIN; CODE_FIRST_ANSWER];
        answer[1..].copy_from_slice(self.cost_and_salt());
        answer
    }

    /// Both messages have their length in front, and the rest always has the same. The ID of the device is in it, so
    /// both confirmations and all keys cover it.
    pub(crate) fn transcript(&self, hello: &[u8], welcome: &[u8], device: DeviceId) -> Sha256 {
        let length = |message: &[u8]| (message.len() as u32).to_le_bytes();
        let context = [
            CONTEXT,
            &length(hello),
            hello,
            &length(welcome),
            welcome,
            self.cost_and_salt(),
            &device.bytes(),
        ];
        transcript(&context, b"auris app", b"auris device")
    }
}

/// Without its bytes, so that they never get into a log.
impl fmt::Debug for CodeRecord<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("CodeRecord(secret)")
    }
}

/// The phone that wants to prove the code, and what it has sent so far.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// A number that no other connection since the start had.
    pub connection: u32,
    /// As for [`crate::Pairing::check`].
    pub known: Option<PhoneId>,
    /// As for [`crate::Pairing::check`].
    pub taken: Option<usize>,
    /// The whole messages, with their header and without frames: the Hello that counts, and the Welcome to it.
    pub hello: &'a [u8],
    pub welcome: &'a [u8],
    /// The proof in its `Prove` that begins with [`CODE_SHARE`].
    pub proof: &'a [u8],
}

/// What to do for a phone whose proof runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A piece of the calculation is done. Let Bluetooth work, and ask again.
    Again,
    /// Nothing before this time is over, so that it does not show how long the calculation took.
    Wait { ms: u32 },
    /// The proof for `Continue`. It comes once.
    Send([u8; CODE_ANSWER]),
}

/// The two keys of one connection, one for each direction. They are for sealing messages. Only
/// [`crate::Pairing::finish`] makes them. Never print or store them, and do not move them, because that leaves a copy
/// behind that nobody clears.
///
/// ```compile_fail,E0451
/// let keys = auris_pairing::ConnectionKeys { to_app: [1; 32], to_device: [2; 32] };
/// ```
pub struct ConnectionKeys {
    to_app: [u8; 32],
    to_device: [u8; 32],
}

impl ConnectionKeys {
    /// For what the device sends.
    pub fn to_app(&self) -> &[u8; 32] {
        &self.to_app
    }

    /// For what the app sends.
    pub fn to_device(&self) -> &[u8; 32] {
        &self.to_device
    }
}

impl Drop for ConnectionKeys {
    fn drop(&mut self) {
        self.to_app.zeroize();
        self.to_device.zeroize();
    }
}

/// Without the keys, so that they never get into a log.
impl fmt::Debug for ConnectionKeys {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("ConnectionKeys(secret)")
    }
}

/// What the device keeps of a phone, and the keys of this connection.
pub(crate) fn keys(shared: &[u8; 32]) -> (PhoneId, [u8; 32], ConnectionKeys) {
    let id = derive(shared, PHONE_ID);
    let keys = ConnectionKeys {
        to_app: derive(shared, TO_APP),
        to_device: derive(shared, TO_DEVICE),
    };
    let id = PhoneId(core::array::from_fn(|n| id[n]));
    (id, derive(shared, PHONE_KEY), keys)
}

/// What follows the byte of the step. Nothing if it is another step.
pub(crate) fn after(step: u8, proof: &[u8]) -> &[u8] {
    match proof {
        [first, rest @ ..] if *first == step => rest,
        _ => &[],
    }
}
