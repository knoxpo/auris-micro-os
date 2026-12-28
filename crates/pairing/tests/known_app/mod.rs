//! The phone side of the proof of a known phone, for the tests. It follows proposals/connect-pairing.md and
//! shares no code with the device side. Also puts phones into the flash of a device, without the label code.
#![allow(dead_code, reason = "each test file uses a part")]

use auris_pairing::*;
use auris_storage::{Key, Owner, SYSTEM_OWNERS};

#[path = "../common/kept.rs"]
mod kept;
pub use kept::*;

use crate::common::{Device, phones, sim::Rng};

/// What this phone is in flash.
pub fn phone(n: u8, role: Role) -> Phone {
    Phone {
        role,
        id: PhoneId([n; 16]),
        key: [n ^ 0x55; 32],
        bond: [n ^ 0xAA; 40],
    }
}

/// Written here once more, because a change of the record would lose what devices hold.
pub fn put(d: &mut Device, place: usize, phone: &Phone) {
    let key = Key::pairing(Owner::new(SYSTEM_OWNERS + 2, 1), place as u16 + 1, 89);
    let role = [phone.role as u8];
    let record = [&role[..], &phone.id.0, &phone.key, &phone.bond].concat();
    d.storage.set(&mut d.flash, &key, &record).unwrap();
    assert_eq!(all(d)[place].as_ref(), Some(phone));
}

/// Everything that the device has stored of phones.
pub fn all(d: &mut Device) -> [Option<Phone>; PHONES] {
    phones(&d.storage, &mut d.flash).unwrap()
}

/// As after a right label code: the first phone is the owner.
pub fn pair(d: &mut Device, n: u8) {
    let phones = all(d);
    let is_owner = |phone: &Phone| phone.role == Role::Owner;
    let role = match phones.iter().flatten().any(is_owner) {
        true => Role::User,
        false => Role::Owner,
    };
    let free = phones.iter().position(Option::is_none).unwrap();
    put(d, free, &phone(n, role));
}

/// A whole proof of this phone, in a connection of its own. `None` if the app or the device refuses.
pub fn prove(d: &mut Device, kept: &Kept, seed: u64) -> Option<KnownProof> {
    let mut known = KnownPhones::new(DeviceId::from_random(kept.device).unwrap());
    let (hello, welcome) = (b"hello", b"welcome");
    let mut rng = Rng(seed);
    let app = App::new(kept, hello, welcome, rng.bytes(32).try_into().unwrap());
    let mut proof = KnownProof::new(hello, welcome);
    let fill = |to: &mut [u8]| {
        to.copy_from_slice(&rng.bytes(64));
        true
    };
    let first = app.first_prove();
    let answer = proof.begin(&mut known, &d.storage, &mut d.flash, &first, fill, d.now);
    let Some(sure) = app.second_prove(&answer.unwrap()) else {
        // The app stops here. An attacker goes on.
        let wrong = [SECOND; SECOND_PROVE];
        let refused = proof.finish(&d.storage, &mut d.flash, &wrong, d.now);
        assert_eq!(refused.unwrap_err(), Refusal::NotProved);
        return None;
    };
    let proved = proof.finish(&d.storage, &mut d.flash, &sure.second_prove, d.now);
    let proved = proved.unwrap();
    assert_eq!((proved.id().0, proved.role() as u8), (kept.id, sure.role));
    assert_eq!(
        (proved.to_app(), proved.to_device()),
        (&sure.to_app, &sure.to_device)
    );
    Some(proof)
}
