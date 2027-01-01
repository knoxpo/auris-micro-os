//! The app of a phone that the device knows, and what it keeps. It follows proposals/connect-pairing.md and shares no code with the device
//! side.

use sha2::{Digest, Sha256};

fn hmac(key: &[u8; 32], message: &[u8]) -> [u8; 32] {
    let pad = |byte: u8| {
        let mut block = [byte; 64];
        block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        block.to_vec()
    };
    let inner = Sha256::digest([pad(0x36), message.to_vec()].concat());
    Sha256::digest([pad(0x5C), inner.to_vec()].concat()).into()
}

/// The keys from the end of a proof, one for each direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofKeys {
    pub to_app: [u8; 32],
    pub to_device: [u8; 32],
}

/// What the app keeps after its first proof, with the label code.
#[derive(Clone)]
pub struct Kept {
    pub device: [u8; 16],
    pub id: [u8; 16],
    pub key: [u8; 32],
}

impl Kept {
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.device[..], &self.id, &self.key].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (device, rest) = bytes.split_first_chunk()?;
        let (id, key) = rest.split_first_chunk()?;
        let key = key.try_into().ok()?;
        Some(Self {
            device: *device,
            id: *id,
            key,
        })
    }

    /// What the app calculates from the shared key of the proof of the label code.
    pub fn from_label(shared: &[u8; 32], device: [u8; 16]) -> Self {
        Self {
            device,
            id: *from_label(shared, "phone id").first_chunk().unwrap(),
            key: from_label(shared, "phone key"),
        }
    }
}

impl ProofKeys {
    /// Those of the connection in which the label code was proved.
    pub fn from_label(shared: &[u8; 32]) -> Self {
        Self {
            to_app: from_label(shared, "key from auris device"),
            to_device: from_label(shared, "key from auris app"),
        }
    }
}

/// The ID of the device in its answer. It counts only if the app was content with the confirmation in the same answer.
pub fn device_in(answer: &[u8]) -> [u8; 16] {
    answer[98..].try_into().unwrap()
}

/// A value that comes out of the proof of the label code.
pub fn from_label(shared: &[u8; 32], name: &str) -> [u8; 32] {
    let name = format!("auris label code 1: {name}\0\x01");
    hmac(&hmac(&[0; 32], shared), name.as_bytes())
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

impl Sure {
    pub fn keys(&self) -> ProofKeys {
        ProofKeys {
            to_app: self.to_app,
            to_device: self.to_device,
        }
    }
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
