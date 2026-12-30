//! The fixed messages of the phone, and the random numbers of the device. They were calculated on a computer, and are
//! those of the last case for a known phone, which is about the first case for the label code.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

const CASES: &str = include_str!("../../../../crates/pairing/tests/label_code.txt");
const KNOWN: &str = include_str!("../../../../crates/pairing/tests/known_phone.txt");

/// A value of the label code. Used in constants only, so that no secret is in RAM.
pub const fn value<const N: usize>(name: &str) -> [u8; N] {
    value_from(CASES.as_bytes(), 0, name)
}

/// The same for the known phone.
pub const fn known<const N: usize>(name: &str) -> [u8; N] {
    let text = KNOWN.as_bytes();
    let mut at = text.len() - 1;
    while !(text[at - 1] == b'\n' && text[at - 2] == b'\n') {
        at -= 1;
    }
    value_from(text, at, name)
}

const fn value_from<const N: usize>(text: &[u8], mut at: usize, name: &str) -> [u8; N] {
    let name = name.as_bytes();
    loop {
        let mut n = 0;
        while n < name.len() && text[at + n] == name[n] {
            n += 1;
        }
        if n == name.len() && text[at + n] == b' ' {
            at += n + 1;
            break;
        }
        while text[at] != b'\n' {
            at += 1;
        }
        at += 1;
    }
    let mut out = [0; N];
    let mut n = 0;
    while n < N {
        out[n] = digit(text[at + 2 * n]) << 4 | digit(text[at + 2 * n + 1]);
        n += 1;
    }
    assert!(text[at + 2 * N] == b'\n');
    out
}

const fn digit(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("no hex digit"),
    }
}

pub const DEVICE: [u8; 16] = known("device");
pub static RECORD: [u8; 247] = value("record");
pub static HELLO: [u8; 10] = value("hello");
pub static WELCOME: [u8; 11] = value("welcome");
pub static SHARE: [u8; 66] = value("prove_2");
pub static ANSWER: [u8; 114] = value("continue_2");
pub static CONFIRM: [u8; 33] = value("prove_3");
pub static KNOWN_WELCOME: [u8; 11] = known("welcome");
pub static FIRST: [u8; 49] = known("first_prove");
pub static CONTINUE: [u8; 65] = known("continue");
pub static SECOND: [u8; 33] = known("second_prove");
static Y: [u8; 32] = value("y");
static TURN: AtomicU32 = AtomicU32::new(0);
static NUMBER: [u8; 32] = known("device_number");

/// The first half of a key of the connection, with which AES works.
pub const fn half(key: [u8; 32]) -> [u8; 16] {
    let mut half = [0; 16];
    let mut n = 0;
    while n < 16 {
        half[n] = key[n];
        n += 1;
    }
    half
}

/// The device asks for 32 bytes for the label code, and for 64 for a known phone.
pub fn random(to: &mut [u8]) -> bool {
    match to.split_at_mut(32) {
        (first, []) => first.copy_from_slice(&Y),
        (first, rest) => {
            first.copy_from_slice(&NUMBER);
            // The device takes none twice in a row. The first is the fixed one.
            let turn = TURN.fetch_add(1, Relaxed);
            for (byte, turn) in first.iter_mut().zip(turn.to_le_bytes()) {
                *byte ^= turn;
            }
            rest.fill(1);
        }
    }
    true
}
