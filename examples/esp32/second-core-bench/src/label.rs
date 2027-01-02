//! The check of a label code, as a long calculation. The flash and all random numbers are simulated, so both cores
//! can do it, and it changes nothing on the board.

use auris_boot::{Flash, Region};
use auris_chip_esp32::timer;
use auris_pairing::*;
use auris_storage::{Error, Layout, Storage};

const CASES: &[u8] = include_bytes!("../../../../crates/pairing/tests/label_code.txt");

/// A value of the first case in that file.
const fn value<const N: usize>(name: &str) -> [u8; N] {
    let name = name.as_bytes();
    let mut at = 0;
    loop {
        let mut n = 0;
        while n < name.len() && CASES[at + n] == name[n] {
            n += 1;
        }
        if n == name.len() && CASES[at + n] == b' ' {
            at += n + 1;
            break;
        }
        while CASES[at] != b'\n' {
            at += 1;
        }
        at += 1;
    }
    let mut out = [0; N];
    let mut n = 0;
    while n < N {
        out[n] = digit(CASES[at + 2 * n]) << 4 | digit(CASES[at + 2 * n + 1]);
        n += 1;
    }
    out
}

const fn digit(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("no hex digit"),
    }
}

static RECORD: [u8; CODE_RECORD] = value("record");
static HELLO: [u8; 10] = value("hello");
static WELCOME: [u8; 11] = value("welcome");
static SHARE: [u8; 66] = value("prove_2");
static ANSWER: [u8; CODE_ANSWER] = value("continue_2");
static Y: [u8; 32] = value("y");

const SECTOR: u32 = 4096;
const SIZE: usize = 8 * SECTOR as usize;

/// As a real flash: writing only clears bits.
pub struct Simulated(pub [u8; SIZE]);
impl Flash for Simulated {
    type Error = ();
    fn read(&mut self, offset: u32, to: &mut [u8]) -> Result<(), ()> {
        to.copy_from_slice(&self.0[offset as usize..][..to.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
        for (to, from) in self.0[offset as usize..].iter_mut().zip(data) {
            *to &= from;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
        self.0[offset as usize..][..SECTOR as usize].fill(0xFF);
        Ok(())
    }
}

fn clear(_: &mut Storage, _: &mut Simulated) -> Result<(), Error<()>> {
    Ok(())
}

/// Calculates the answer to the share of a phone. Returns how many microseconds its three pieces took.
///
/// # Panics
/// If the answer is wrong.
#[inline(never)]
pub fn check_code(flash: &mut Simulated) -> u32 {
    flash.0.fill(0xFF);
    let region = Region {
        start: 0,
        end: SIZE as u32,
    };
    let mut storage = Storage::open(flash, &Layout::new(region, SECTOR)).unwrap();
    let device = DeviceId::from_random(value("device")).unwrap();
    let mut pairing = Pairing::open(&mut storage, flash, device, 0, clear).unwrap();
    let now = LONGEST_WAIT_MS;
    pairing.button(now);
    let phone = Candidate {
        connection: 1,
        known: None,
        taken: None,
        hello: &HELLO,
        welcome: &WELCOME,
        proof: &SHARE,
    };
    let record = CodeRecord::new(&RECORD).unwrap();
    let fill = |to: &mut [u8]| {
        to.copy_from_slice(&Y);
        true
    };
    pairing
        .start(&mut storage, flash, &record, &phone, fill, now)
        .unwrap();
    let begin = timer::now();
    for _ in 0..3 {
        assert!(matches!(pairing.answer(1, now), Ok(Answer::Again)));
    }
    let took = timer::now() - begin;
    let answer = pairing.answer(1, now + ANSWER_MS);
    assert!(matches!(answer, Ok(Answer::Send(answer)) if answer == ANSWER));
    took as u32
}
