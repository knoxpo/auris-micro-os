//! The phone side of the proof of a known phone, for the tests. It follows proposals/connect-pairing.md and
//! shares no code with the device side. Also puts phones into the flash of a device, without the label code.
#![allow(dead_code, reason = "each test file uses a part")]

use auris_pairing::{PHONES, Phone, PhoneId, Role, phones};
use auris_storage::{Key, Owner, SYSTEM_OWNERS};
use sha2::{Digest, Sha256};

use crate::common::Device;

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

fn hmac(key: &[u8; 32], message: &[u8]) -> [u8; 32] {
    let pad = |byte: u8| {
        let mut block = [byte; 64];
        block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        block.to_vec()
    };
    let inner = Sha256::digest([pad(0x36), message.to_vec()].concat());
    Sha256::digest([pad(0x5C), inner.to_vec()].concat()).into()
}

/// What the app keeps after its first proof, with the label code.
#[derive(Clone)]
pub struct Kept {
    pub device: [u8; 16],
    pub id: [u8; 16],
    pub key: [u8; 32],
}

/// One proof in one connection.
#[derive(Clone)]
pub struct App {
    kept: Kept,
    start: [u8; 32],
    number: [u8; 32],
}

/// What the app knows once the device has shown the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sure {
    pub second_prove: Vec<u8>,
    /// 1 for a user, 2 for the owner. `Proved` has to say the same.
    pub role: u8,
    pub to_app: [u8; 32],
    pub to_device: [u8; 32],
}

impl App {
    pub fn new(kept: &Kept, hello: &[u8], welcome: &[u8], number: [u8; 32]) -> Self {
        let mut all = b"auris known phone 1: start\0".to_vec();
        for message in [hello, welcome] {
            all.extend((message.len() as u32).to_le_bytes());
            all.extend(message);
        }
        Self {
            kept: kept.clone(),
            start: Sha256::digest(all).into(),
            number,
        }
    }

    pub fn first_prove(&self) -> Vec<u8> {
        [&[0x10][..], &self.kept.id, &self.number].concat()
    }

    /// `None` if this device does not have the key. Then the app sends nothing more.
    pub fn second_prove(&self, proof: &[u8]) -> Option<Sure> {
        let (&[0x10], rest) = proof.split_first_chunk()? else {
            return None;
        };
        let (number, shown) = rest.split_at_checked(32)?;
        [2, 1].into_iter().find_map(|role| {
            let value = |name: &str, last: &[u8]| {
                let Kept { device, id, key } = &self.kept;
                let name = format!("auris known phone 1: {name}\0");
                let parts: [&[u8]; 8] = [
                    name.as_bytes(),
                    &self.start,
                    device,
                    id,
                    &[role],
                    &self.number,
                    number,
                    last,
                ];
                hmac(key, &parts.concat())
            };
            (value("proof of auris device", &[]) == shown).then(|| Sure {
                second_prove: [&[0x11][..], &value("proof of auris app", &[])].concat(),
                role,
                to_app: value("key from auris device", &[1]),
                to_device: value("key from auris app", &[1]),
            })
        })
    }
}
