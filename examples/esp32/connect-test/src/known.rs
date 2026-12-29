//! The proof of a phone that comes back, calculated by the phone. The fixed messages work only once in a row, because the
//! device takes no random number twice. It follows proposals/connect-pairing.md, as `crates/pairing/tests/common/kept.rs`.

use auris_seal::{Keys, Sealing, Side};
use sha2::{Digest, Sha256};

use super::values::{DEVICE, HELLO, KNOWN_WELCOME, value};

const ID: [u8; 16] = value("phone_id");
const OWNER: u8 = 2;

fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    parts.iter().for_each(|part| hash.update(part));
    hash.finalize().into()
}

/// One proof in one connection.
pub struct Proof {
    start: [u8; 32],
    number: [u8; 32],
    device_number: [u8; 32],
}

impl Proof {
    /// `number` has to be a new one each time.
    pub fn new(number: u32) -> Self {
        let length = |message: &[u8]| (message.len() as u32).to_le_bytes();
        let mut own = [0x5A; 32];
        own[..4].copy_from_slice(&number.to_le_bytes());
        Self {
            start: hash(&[
                b"auris known phone 1: start\0",
                &length(&HELLO),
                &HELLO,
                &length(&KNOWN_WELCOME),
                &KNOWN_WELCOME,
            ]),
            number: own,
            device_number: [0; 32],
        }
    }

    pub fn first(&self) -> [u8; 49] {
        let mut out = [0x10; 49];
        out[1..17].copy_from_slice(&ID);
        out[17..].copy_from_slice(&self.number);
        out
    }

    fn value(&self, name: &str, last: &[u8]) -> [u8; 32] {
        const KEY: [u8; 32] = value("phone_key");
        let pad = |byte: u8| {
            let mut block = [byte; 64];
            block.iter_mut().zip(KEY).for_each(|(b, k)| *b ^= k);
            block
        };
        let inner = hash(&[
            &pad(0x36),
            b"auris known phone 1: ",
            name.as_bytes(),
            b"\0",
            &self.start,
            &DEVICE,
            &ID,
            &[OWNER],
            &self.number,
            &self.device_number,
            last,
        ]);
        hash(&[&pad(0x5C), &inner])
    }

    /// Looks at the fields of `Continue`, and gives the second part. Only the right device gets it.
    pub fn second(&mut self, answer: &[u8]) -> [u8; 33] {
        assert_eq!((answer.len(), answer[0]), (65, 0x10));
        self.device_number.copy_from_slice(&answer[1..33]);
        let shown = self.value("proof of auris device", &[]);
        assert_eq!(answer[33..], shown, "the device shows the key of the phone");
        let mut out = [0x11; 33];
        out[1..].copy_from_slice(&self.value("proof of auris app", &[]));
        out
    }

    pub fn starts(&self, sealing: &mut Sealing) {
        let half = |name| *self.value(name, &[1]).first_chunk::<16>().unwrap();
        let keys = Keys {
            from_app: &mut half("key from auris app"),
            from_device: &mut half("key from auris device"),
        };
        sealing.start(Side::App, keys).unwrap();
    }
}
