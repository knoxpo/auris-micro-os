//! With a pretended part, on your computer.

use core::cell::RefCell;

use embedded_hal::i2c::{ErrorKind, ErrorType, NoAcknowledgeSource, Operation};

use super::*;

const NOBODY: ErrorKind = ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address);

// CHANGE: let it answer as the datasheet says. It has the same mistakes as your reading of it.
struct Part {
    who_am_i: u8,
    value: u16,
    /// Milliseconds until the running measurement is done.
    left_ms: Option<u32>,
    /// This transfer fails, counted from 1.
    fails: u32,
    transfers: u32,
}

/// The bus and the delay at once, so that time passes for the part too.
struct Shared<'a>(&'a RefCell<Part>);

impl ErrorType for Shared<'_> {
    type Error = ErrorKind;
}

impl I2c for Shared<'_> {
    fn transaction(&mut self, address: u8, all: &mut [Operation]) -> Result<(), ErrorKind> {
        let mut part = self.0.borrow_mut();
        part.transfers += 1;
        if address != 0x44 || part.transfers == part.fails {
            return Err(NOBODY);
        }
        match all {
            [Operation::Write([WHO_AM_I]), Operation::Read(answer)] => {
                answer.copy_from_slice(&[part.who_am_i]);
            }
            [Operation::Write([MEASURE])] => part.left_ms = Some(MEASURE_MS),
            [Operation::Write([RESULT]), Operation::Read(answer)] => {
                assert_eq!(part.left_ms, Some(0), "it is not done yet");
                answer.copy_from_slice(&part.value.to_be_bytes());
            }
            _ => panic!("the part does not know this transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Shared<'_> {
    fn delay_ns(&mut self, ns: u32) {
        let mut part = self.0.borrow_mut();
        part.left_ms = part.left_ms.map(|left| left.saturating_sub(ns / 1_000_000));
    }
}

/// Measures twice with the same driver.
fn measure(who_am_i: u8, fails: u32) -> [Result<Reading, Error<ErrorKind>>; 2] {
    let part = RefCell::new(Part {
        who_am_i,
        value: 1234,
        left_ms: None,
        fails,
        transfers: 0,
    });
    let mut driver = {type}::new(Shared(&part), 0x44);
    [(); 2].map(|()| driver.measure(&mut Shared(&part)))
}

const GOOD: Result<Reading, Error<ErrorKind>> = Ok(Reading { raw: 1234 });

#[test]
fn it_measures() {
    assert_eq!(measure(MY_PART, 0), [GOOD; 2]);
}

#[test]
fn another_part_at_the_address_is_an_error() {
    assert_eq!(measure(0, 0), [Err(Error::WrongDevice); 2]);
}

#[test]
fn a_transfer_that_fails_is_an_error_and_the_next_call_works() {
    for transfer in 1..=3 {
        assert_eq!(measure(MY_PART, transfer), [Err(Error::Bus(NOBODY)), GOOD]);
    }
}
