//! A phone that knows the label code, and what it does with the rules of a device. Its proof is in `tools/phone`.
//! **For tests only:** its random numbers, and those of the device, are always the same here.
//! So a phone with the same number always gets the same ID and key.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use auris_boot::Flash;
use auris_pairing::*;
pub use auris_phone::label::Knows;
use auris_storage::Storage;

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

/// The app that knows this label code.
pub fn knows() -> Knows {
    Knows {
        hello: HELLO.clone(),
        welcome: WELCOME.clone(),
        cost_and_salt: value("continue_1")[1..].to_vec(),
        ..Knows::new(value("w0"), value("w1"))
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
        let app = knows();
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
    bond: &[u8; 47],
    now: u64,
) -> Result<Paired, Refusal> {
    static CONFIRMS: LazyLock<Mutex<Confirms>> = LazyLock::new(Mutex::default);
    let (answer, now) = answer(pairing, connection, now)?;
    let confirm = CONFIRMS
        .lock()
        .unwrap()
        .entry((number, answer.to_vec()))
        .or_insert_with(|| knows().confirm(number, &answer).unwrap().0)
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
    bond: &[u8; 47],
    now: u64,
) -> Result<Paired, Refusal> {
    let paired = pairing.finish(storage, flash, connection, confirm, bond, &mut None, now)?;
    IDS.lock().unwrap()[usize::from(number)] = Some(paired.id());
    Ok(paired)
}
