//! The app of a phone that knows the label code. Its side of SPAKE2+ is the package `spake2plus`, so that not both
//! sides are from us. **For tests only:** its random numbers, and those of the device, are always the same here.
//! So a phone with the same number always gets the same ID and key.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use auris_boot::Flash;
use auris_pairing::*;
use auris_storage::Storage;
use spake2plus::{
    ConfirmV, Context, P256Sha256, Prover, ProverSecret, ShareV,
    rand_core::{Infallible, TryCryptoRng, TryRng},
};

/// A value of the first case that `label_code.py` has calculated.
fn value(name: &str) -> Vec<u8> {
    let cases = include_str!("../label_code.txt");
    let mut lines = cases.lines().filter_map(|line| line.split_once(' '));
    let text = lines.find(|line| line.0 == name).unwrap().1;
    let byte = |at| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(byte).collect()
}

static RECORD: LazyLock<[u8; CODE_RECORD]> = LazyLock::new(|| value("record").try_into().unwrap());

/// What the device has of the code on its label.
pub fn record() -> CodeRecord<'static> {
    CodeRecord::new(&RECORD).unwrap()
}

/// The ID of the device in all tests that do not name another one.
pub static DEVICE: LazyLock<[u8; 16]> = LazyLock::new(|| value("device").try_into().unwrap());

/// Hello and Welcome of proposals/connect-protocol.md, without their frame.
pub static HELLO: LazyLock<Vec<u8>> = LazyLock::new(|| value("hello"));
pub static WELCOME: LazyLock<Vec<u8>> = LazyLock::new(|| value("welcome"));

/// Always the same number.
struct Number(u8);
impl TryRng for Number {
    type Error = Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        unreachable!()
    }
    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        unreachable!()
    }
    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), Infallible> {
        to.fill(self.0);
        Ok(())
    }
}
impl TryCryptoRng for Number {}

/// Everything that both sides have to agree on.
#[derive(Clone)]
pub struct Knows {
    pub w0: Vec<u8>,
    pub w1: Vec<u8>,
    pub hello: Vec<u8>,
    pub welcome: Vec<u8>,
    pub cost_and_salt: Vec<u8>,
}

impl Default for Knows {
    fn default() -> Self {
        Self {
            w0: value("w0"),
            w1: value("w1"),
            hello: HELLO.clone(),
            welcome: WELCOME.clone(),
            cost_and_salt: value("continue_1")[1..].to_vec(),
        }
    }
}

impl Knows {
    /// The library wants the context at once, but the ID of the device comes only with its share. So the app begins once
    /// more then, with the same number. The share of the app does not depend on the context.
    fn begin<R>(
        &self,
        number: u8,
        device: &[u8],
        with: impl FnOnce(Prover<P256Sha256>, Vec<u8>) -> R,
    ) -> R {
        let code = [&[0; 8][..], &self.w0, &[0; 8], &self.w1].concat();
        let secret = ProverSecret::from_pbkdf_output(&code).unwrap();
        let mut context = b"auris label code 1: context\0".to_vec();
        for message in [&self.hello, &self.welcome] {
            context.extend((message.len() as u32).to_le_bytes());
            context.extend(message);
        }
        context.extend(&self.cost_and_salt);
        context.extend(device);
        let context = Context {
            context: &context,
            prover_id: b"auris app",
            verifier_id: b"auris device",
        };
        let (prover, share) = Prover::start(&secret, &context, &mut Number(number));
        with(prover, [&[CODE_SHARE], &share.as_bytes()[..]].concat())
    }

    /// The proof with the share.
    pub fn share(&self, number: u8) -> Vec<u8> {
        self.begin(number, &[], |_, share| share)
    }

    /// The last proof, and the shared key. `None` if the answer of the device shows that it does not know the code, or that
    /// somebody has changed it or the ID of the device in it. It has 114 bytes, and nothing else will do.
    pub fn confirm(&self, number: u8, answer: &[u8]) -> Option<(Vec<u8>, [u8; 32])> {
        if answer.len() != 114 || answer[0] != CODE_SHARE {
            return None;
        }
        let share = ShareV::from_bytes(&answer[1..66]).ok()?;
        let confirm = ConfirmV::from_bytes(&answer[66..98]).unwrap();
        self.begin(number, &answer[98..], |prover, _| {
            let (confirm, shared) = prover.receive(&share).ok()?.finish(&confirm).ok()?;
            let shared = shared.as_bytes()[..].try_into().unwrap();
            Some(([&[CODE_CONFIRM], &confirm.as_bytes()[..]].concat(), shared))
        })
    }
}

/// The random numbers of the device.
pub fn fill(to: &mut [u8]) -> bool {
    to.fill(0x42);
    true
}

/// The share of this phone comes to the device.
pub fn start<F: Flash>(
    pairing: &mut Pairing,
    place: (&mut Storage, &mut F),
    connection: u32,
    known: Option<PhoneId>,
    number: u8,
    now: u64,
) -> Result<(), Refusal> {
    start_at(pairing, place, connection, (known, None), number, now)
}

/// The same, and Bluetooth says that the known phone in the place `taken` has its address.
pub fn start_at<F: Flash>(
    pairing: &mut Pairing,
    (storage, flash): (&mut Storage, &mut F),
    connection: u32,
    (known, taken): (Option<PhoneId>, Option<usize>),
    number: u8,
    now: u64,
) -> Result<(), Refusal> {
    static SHARES: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
        let app = Knows::default();
        (0..32).map(|number| app.share(number.max(1))).collect()
    });
    let phone = Candidate {
        connection,
        known,
        taken,
        hello: &HELLO,
        welcome: &WELCOME,
        proof: &SHARES[usize::from(number)],
    };
    pairing.start(storage, flash, &record(), &phone, fill, now)
}

/// Asks the device for its answer until it comes. Gives the time then, too.
pub fn answer(
    pairing: &mut Pairing,
    connection: u32,
    mut now: u64,
) -> Result<([u8; CODE_ANSWER], u64), Refusal> {
    loop {
        match pairing.answer(connection, now)? {
            Answer::Again => {}
            Answer::Wait { ms } => now += u64::from(ms),
            Answer::Send(answer) => return Ok((answer, now)),
        }
    }
}

/// By the phone and the answer that it got.
type Confirms = HashMap<(u8, Vec<u8>), Vec<u8>>;

static IDS: Mutex<[Option<PhoneId>; 32]> = Mutex::new([None; 32]);

/// The ID of a phone that has paired since this program began, in whatever device.
pub fn id(number: u8) -> PhoneId {
    let id = IDS.lock().unwrap()[usize::from(number)];
    id.expect("it has never paired")
}

/// The rest of the proof: the answer of the device, which the app checks, and its confirmation.
pub fn finish<F: Flash>(
    pairing: &mut Pairing,
    (storage, flash): (&mut Storage, &mut F),
    connection: u32,
    number: u8,
    bond: &[u8; 40],
    now: u64,
) -> Result<Paired, Refusal> {
    static CONFIRMS: LazyLock<Mutex<Confirms>> = LazyLock::new(Mutex::default);
    let (answer, now) = answer(pairing, connection, now)?;
    let confirm = CONFIRMS
        .lock()
        .unwrap()
        .entry((number, answer.to_vec()))
        .or_insert_with(|| Knows::default().confirm(number, &answer).unwrap().0)
        .clone();
    last(
        pairing,
        (storage, flash),
        connection,
        (number, &confirm),
        bond,
        now,
    )
}

/// The confirmation of this phone comes to the device.
pub fn last<F: Flash>(
    pairing: &mut Pairing,
    (storage, flash): (&mut Storage, &mut F),
    connection: u32,
    (number, confirm): (u8, &[u8]),
    bond: &[u8; 40],
    now: u64,
) -> Result<Paired, Refusal> {
    let paired = pairing.finish(storage, flash, connection, confirm, bond, &mut None, now)?;
    IDS.lock().unwrap()[usize::from(number)] = Some(paired.id());
    Ok(paired)
}
