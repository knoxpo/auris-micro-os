//! The proof of a phone that comes back. Both sides have the phone key from the first proof with the label
//! code, and each shows the other that it has it. This is AKEP2 of Bellare and Rogaway (1993) with
//! HMAC-SHA-256. "The proof of a known phone" in proposals/connect-pairing.md has the exact bytes, where each
//! choice comes from, and what this does not give.
//!
//! **No outside expert has reviewed this code or its messages.** Until messages are sealed with
//! the keys in [`Proved`], which is not built, somebody who relays all messages between the phone and the device can
//! change what comes after the proof. Sealing does not stop him from getting his own Bluetooth keys stored:
//! [`Proved::replace_bond`].

use core::{fmt, hint::black_box, ops::Range};

use auris_boot::Flash;
use auris_storage::Storage;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::{
    DeviceId, PROOF_MS, Phone, PhoneId, Refusal, Role, phones,
    records::{PHONES, is_resetting},
};

/// The first byte of the first message of the app, and of the answer to it.
pub const FIRST: u8 = 0x10;
/// The first byte of the second message of the app.
pub const SECOND: u8 = 0x11;
/// The proof in the first `Prove`: [`FIRST`], phone ID, random number of the app.
pub const FIRST_PROVE: usize = 1 + 16 + 32;
/// The proof in `Continue`: [`FIRST`], random number of the device, its HMAC.
pub const CONTINUE: usize = 1 + 32 + 32;
/// The proof in the second `Prove`: [`SECOND`], the HMAC of the app.
pub const SECOND_PROVE: usize = 1 + 32;

/// What each value is for. No name is the start of another one, because each ends with a zero byte. So no value
/// can stand for another one, and nothing that the device sends is what it expects from the app.
const START: &[u8] = b"auris known phone 1: start\0";
const DEVICE_PROOF: &[u8] = b"auris known phone 1: proof of auris device\0";
const APP_PROOF: &[u8] = b"auris known phone 1: proof of auris app\0";
const TO_APP: &[u8] = b"auris known phone 1: key from auris device\0";
const TO_DEVICE: &[u8] = b"auris known phone 1: key from auris app\0";

/// Where the address of the phone is in its Bluetooth keys, with its kind in front: see `Key` of `auris::bluetooth`.
const ADDRESS: Range<usize> = 1..8;

/// The stack below a call that may still hold secrets, for the largest one here.
const USED_STACK: usize = 4608;

/// One for the whole device, for all connections.
pub struct KnownPhones {
    device: DeviceId,
    /// The last random number of the device.
    last: [u8; 32],
}

impl KnownPhones {
    pub fn new(device: DeviceId) -> Self {
        Self {
            device,
            last: [0; 32],
        }
    }

    /// The random number of the device, and a key for a phone that is not known. A generator that fails, stands
    /// still or gives the same number twice is refused. One that repeats after a restart is not noticed.
    fn random(&mut self, fill: impl FnOnce(&mut [u8]) -> bool) -> Option<[[u8; 32]; 2]> {
        let mut random = [0; 64];
        if !fill(&mut random) {
            return None;
        }
        let halves = [0, 32].map(|from| core::array::from_fn(|n| random[from + n]));
        let [number, other] = halves;
        if number == [0; 32] || other == [0; 32] || number == other || number == self.last {
            return None;
        }
        self.last = number;
        Some(halves)
    }
}

/// A phone that has shown its key in this connection. Only [`KnownProof::finish`] makes one. It cannot be copied,
/// and it ends with its [`KnownProof`].
///
/// ```compile_fail,E0451
/// use auris_pairing::{PhoneId, Proved, Role};
/// let (id, role) = (PhoneId([1; 16]), Role::Owner);
/// let proved = Proved { id, role, to_app: [2; 32], to_device: [3; 32] };
/// ```
pub struct Proved {
    id: PhoneId,
    role: Role,
    to_app: [u8; 32],
    to_device: [u8; 32],
}

impl Proved {
    pub fn id(&self) -> PhoneId {
        self.id
    }

    /// As stored when the proof ended. After [`crate::Pairing::forget_others`] and a reset, the program has to
    /// end the connections of the phones that are gone.
    pub fn role(&self) -> Role {
        self.role
    }

    /// The key of this connection for what the device sends. It is for sealing messages, which does not exist yet.
    /// Never print, store or copy it.
    pub fn to_app(&self) -> &[u8; 32] {
        &self.to_app
    }

    /// The same for what the app sends.
    pub fn to_device(&self) -> &[u8; 32] {
        &self.to_device
    }

    /// Stores the new Bluetooth keys of this phone in place of its old ones, because it has forgotten the device
    /// in its Bluetooth settings and has paired again. Its ID, key and role stay. When this returns, the new ones
    /// are in flash and the old ones are erased. After an error or a power cut it is either the old or the new
    /// ones, and with the old ones the phone has to pair once more, but needs no label code.
    ///
    /// `bond` is `to_bytes` of the key that `auris::bluetooth` gives. **It has to come from the connection of this
    /// proof.** `taken` is the place of a known phone that has the same address, as the reason `Taken` of
    /// `auris::bluetooth` names it. If that is another phone, or if another record has this address, this one is
    /// refused, so that no phone can take the address of another one.
    ///
    /// **The new keys may be those of a relay.** Somebody who has paired with the phone and with the device, and
    /// passes the proof on unchanged, gets his own keys stored here. The app cannot see the keys of Bluetooth, so the
    /// proof does not cover them, and sealed messages do not change that. He can then come back without the button
    /// and use the values with `paired`, until this phone gets new keys again, is removed, or the device is reset. He
    /// gets no role, and not the phone key. So that he cannot become the owner with the label code later, the record
    /// remembers that its keys were replaced, and [`crate::Pairing::check`] refuses them the place of the owner.
    ///
    /// Give the list of [`phones`] to Bluetooth again afterwards.
    pub fn replace_bond<F: Flash>(
        &self,
        storage: &mut Storage,
        flash: &mut F,
        taken: Option<usize>,
        bond: &[u8; 40],
    ) -> Result<(), Refusal> {
        apart(|| {
            let mut phones = ready(storage, flash)?;
            let is_mine = |phone: &Option<Phone>| phone.as_ref().is_some_and(|p| p.id == self.id);
            // It may have been removed since its proof.
            let place = phones.iter().position(is_mine).ok_or(Refusal::NotProved)?;
            let mut others = phones.iter().flatten().filter(|p| p.id != self.id);
            let is_taken = others.any(|other| other.bond[ADDRESS] == bond[ADDRESS]);
            if is_taken || taken.is_some_and(|taken| taken != place) {
                return Err(Refusal::NotAllowed);
            }
            let phone = phones[place].as_mut().ok_or(Refusal::NotProved)?;
            if is_same(&phone.bond, bond) {
                return Ok(());
            }
            phone.bond = *bond;
            let stored = phone.store_replaced(storage, flash, place);
            stored.map_err(|_| Refusal::Failed)
        })
    }
}

impl Drop for Proved {
    fn drop(&mut self) {
        self.to_app.zeroize();
        self.to_device.zeroize();
    }
}

/// Without the ID and the keys, so that they never get into a log.
impl fmt::Debug for Proved {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Proved({:?})", self.role)
    }
}

/// Everything that both proofs and both keys cover. Nothing in it is secret.
struct Said {
    /// Hello and Welcome, which hold the versions.
    start: [u8; 32],
    device: DeviceId,
    phone: PhoneId,
    /// What the device has stored. It is never sent here. The app tries both.
    role: Role,
    app_number: [u8; 32],
    device_number: [u8; 32],
}

impl Said {
    /// All parts have a fixed length. `last` is empty for a proof, and 1 for a key, as in HKDF-Expand.
    fn hmac(&self, key: &[u8; 32], name: &[u8], last: &[u8]) -> [u8; 32] {
        hmac(
            key,
            &[
                name,
                &self.start,
                &self.device.bytes(),
                &self.phone.0,
                &[self.role as u8],
                &self.app_number,
                &self.device_number,
                last,
            ],
        )
    }
}

enum State {
    Start([u8; 32]),
    /// The device has answered. `is_known` is false for a phone that was not in the list then.
    Answered {
        said: Said,
        is_known: bool,
        until: u64,
    },
    Proved(Proved),
    /// Nothing helps but a new connection.
    Ended,
}

/// The proof of one connection. Make one for each, when Welcome goes out, and drop it when the connection ends.
/// It allows **one** proof, so a phone without the key gets at most four HMACs out of a connection. A wrong key is
/// not counted beyond that, and does not keep out other phones.
///
/// The first byte of the proof in `Prove` says for which part it is: [`FIRST`] and [`SECOND`] are for this one.
pub struct KnownProof(State);

impl KnownProof {
    /// The whole messages, with their header and without frames: the Hello that counts, and the Welcome to it.
    pub fn new(hello: &[u8], welcome: &[u8]) -> Self {
        let mut hash = Sha256::new_with_prefix(START);
        for message in [hello, welcome] {
            hash.update((message.len() as u32).to_le_bytes());
            hash.update(message);
        }
        Self(State::Start(hash.finalize().into()))
    }

    /// The proof in the first `Prove` has come. Returns the one for `Continue`.
    ///
    /// `fill` fills all bytes with random numbers that nobody can guess, and says whether that worked. Without
    /// them, or if the flash does not work, the phone gets [`Refusal::Failed`].
    ///
    /// The answer to an unknown phone ID looks like any other. That the phone is not known only shows in the
    /// next step, in the same way as a wrong key.
    pub fn begin<F: Flash>(
        &mut self,
        known: &mut KnownPhones,
        storage: &Storage,
        flash: &mut F,
        prove: &[u8],
        fill: impl FnOnce(&mut [u8]) -> bool,
        now_ms: u64,
    ) -> Result<[u8; CONTINUE], Refusal> {
        let State::Start(start) = self.next() else {
            return Err(Refusal::NotProved);
        };
        let prove: &[u8; FIRST_PROVE] = prove.try_into().map_err(|_| Refusal::NotProved)?;
        if prove[0] != FIRST {
            return Err(Refusal::NotProved);
        }
        apart(|| {
            let phones = ready(storage, flash)?;
            let [device_number, nobodys] = known.random(fill).ok_or(Refusal::Failed)?;
            let id = PhoneId(core::array::from_fn(|n| prove[1 + n]));
            let phone = find(&phones, &id);
            let said = Said {
                start,
                device: known.device,
                phone: id,
                role: phone.map_or(Role::User, |phone| phone.role),
                app_number: core::array::from_fn(|n| prove[17 + n]),
                device_number,
            };
            let key = phone.map_or(&nobodys, |phone| &phone.key);
            let mut answer = [FIRST; CONTINUE];
            answer[1..33].copy_from_slice(&device_number);
            answer[33..].copy_from_slice(&said.hmac(key, DEVICE_PROOF, &[]));
            self.0 = State::Answered {
                said,
                is_known: phone.is_some(),
                until: now_ms + PROOF_MS,
            };
            Ok(answer)
        })
    }

    /// The proof in the second `Prove` has come. If it is right, the phone has the role that is stored for it, and
    /// `Proved` may go out. The list of phones is read again, so one that was removed meanwhile is refused.
    ///
    /// Everything that is wrong gives [`Refusal::NotProved`]. Only flash that does not work, or a factory reset
    /// that is not finished, gives [`Refusal::Failed`].
    pub fn finish<F: Flash>(
        &mut self,
        storage: &Storage,
        flash: &mut F,
        prove: &[u8],
        now_ms: u64,
    ) -> Result<&Proved, Refusal> {
        let State::Answered {
            said,
            is_known,
            until,
        } = self.next()
        else {
            return Err(Refusal::NotProved);
        };
        let prove: &[u8; SECOND_PROVE] = prove.try_into().map_err(|_| Refusal::NotProved)?;
        if prove[0] != SECOND || now_ms >= until {
            return Err(Refusal::NotProved);
        }
        apart(|| {
            let phones = ready(storage, flash)?;
            let phone = find(&phones, &said.phone);
            // The work is the same for a phone that is not known.
            let key = phone.map_or(&[0; 32], |phone| &phone.key);
            let is_right = is_same(&said.hmac(key, APP_PROOF, &[]), &prove[1..]);
            let same_role = phone.is_some_and(|phone| phone.role == said.role);
            if !(is_right && is_known && same_role) {
                return Err(Refusal::NotProved);
            }
            self.0 = State::Proved(Proved {
                id: said.phone,
                role: said.role,
                to_app: said.hmac(key, TO_APP, &[1]),
                to_device: said.hmac(key, TO_DEVICE, &[1]),
            });
            Ok(())
        })?;
        self.proved().ok_or(Refusal::NotProved)
    }

    /// Whatever comes next ends the proof, unless it is right. A phone that has proved itself stays so.
    fn next(&mut self) -> State {
        match self.0 {
            State::Proved(_) => State::Ended,
            _ => core::mem::replace(&mut self.0, State::Ended),
        }
    }

    /// The phone, once it has shown its key.
    pub fn proved(&self) -> Option<&Proved> {
        match &self.0 {
            State::Proved(proved) => Some(proved),
            _ => None,
        }
    }
}

/// All phones, or a no that does not depend on which phone asks.
fn ready<F: Flash>(storage: &Storage, flash: &mut F) -> Result<[Option<Phone>; PHONES], Refusal> {
    // After a reset that failed in the middle, some phones can still be there.
    if is_resetting(storage, flash).unwrap_or(true) {
        return Err(Refusal::Failed);
    }
    phones(storage, flash).map_err(|_| Refusal::Failed)
}

/// Looks at all places, whether it has found one or not.
fn find<'a>(phones: &'a [Option<Phone>; PHONES], id: &PhoneId) -> Option<&'a Phone> {
    let all = phones.iter().flatten();
    all.fold(None, |found, phone| {
        if is_same(&phone.id.0, &id.0) {
            Some(phone)
        } else {
            found
        }
    })
}

/// Compares all bytes, so the time does not say how many were right.
fn is_same(a: &[u8], b: &[u8]) -> bool {
    let differ = a
        .iter()
        .zip(b)
        .fold(0, |all, (a, b)| black_box(all | a ^ b));
    a.len() == b.len() && differ == 0
}

/// HMAC-SHA-256 of RFC 2104, with a key of 32 bytes. The parts follow each other without anything between them.
fn hmac(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let begin = |pad: u8| {
        let block: [u8; 64] = core::array::from_fn(|n| key.get(n).unwrap_or(&0) ^ pad);
        Sha256::new_with_prefix(block)
    };
    let mut inner = begin(0x36);
    for part in parts {
        inner.update(part);
    }
    begin(0x5C).chain_update(inner.finalize()).finalize().into()
}

/// Runs `work` in a frame of its own, and then clears the stack that it used. So nothing that `work` leaves there
/// stays, also if it fails. What it returns must not be secret.
fn apart<R>(work: impl FnOnce() -> R) -> R {
    #[inline(never)]
    fn call<R>(work: impl FnOnce() -> R) -> R {
        work()
    }
    #[inline(never)]
    fn clear() {
        let mut stack = [0u8; USED_STACK];
        stack.zeroize();
        black_box(&stack);
    }
    let result = call(work);
    clear();
    result
}

/// Clears each copy that this package reads from flash.
impl Drop for Phone {
    fn drop(&mut self) {
        self.key.zeroize();
        self.bond.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test cases 1, 2 and 7 of RFC 4231 have keys of other lengths. A shorter key is the same as one with zeros
    /// behind it, so 1 and 2 fit.
    #[test]
    fn hmac_gives_the_values_of_rfc_4231() {
        let hex = |bytes: [u8; 32]| bytes.map(|b| format!("{b:02x}")).concat();
        let mut key = [0; 32];
        key[..20].fill(0x0B);
        assert_eq!(
            hex(hmac(&key, &[b"Hi ", b"There"])),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        let mut key = [0; 32];
        key[..4].copy_from_slice(b"Jefe");
        assert_eq!(
            hex(hmac(&key, &[b"what do ya want for nothing?"])),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn only_equal_bytes_are_the_same() {
        let a = [0x5A; 32];
        assert!(is_same(&a, &a));
        for bit in 0..256 {
            let mut b = a;
            b[bit / 8] ^= 1 << (bit % 8);
            assert!(!is_same(&a, &b));
        }
        assert!(!is_same(&a, &a[1..]));
    }
}
