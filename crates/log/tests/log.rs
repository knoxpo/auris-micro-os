//! Messages that go in and come out again.

use std::collections::VecDeque;

use auris_log::{
    Buffer, Loggable, MAX_VALUES, ROOM, Read, Values,
    message::{self, HEAD, Message, PAYLOAD, State},
    read_values,
};

fn back(values: &[u8]) -> Vec<Read<'_>> {
    read_values(values).map(|v| v.expect("good")).collect()
}

fn one(value: impl Loggable) -> Vec<u8> {
    Values::new(&[value.value()]).as_bytes().to_vec()
}

#[test]
fn numbers_come_back_and_small_ones_are_short() {
    for shift in 0..64 {
        for near in [-1i64, 0, 1] {
            let number = (1u64 << shift).wrapping_add_signed(near);
            let bytes = one(number);
            assert_eq!(back(&bytes), [Read::Unsigned(number)]);
            let needed = 8 - number.leading_zeros() as usize / 8;
            assert_eq!(
                bytes.len(),
                1 + if number == 0 { 0 } else { needed },
                "{number}"
            );
            for number in [number as i64, (number as i64).wrapping_neg()] {
                let bytes = one(number);
                assert_eq!(back(&bytes), [Read::Signed(number)]);
                if (-128..128).contains(&number) {
                    assert_eq!(bytes.len(), 1 + usize::from(number != 0), "{number}");
                }
            }
        }
    }
    assert_eq!(back(&one(i64::MIN)), [Read::Signed(i64::MIN)]);
    assert_eq!(back(&one(-3i8)), [Read::Signed(-3)]);
    assert_eq!(back(&one(usize::MAX)), [Read::Unsigned(usize::MAX as u64)]);
}

#[test]
fn other_values_come_back() {
    assert_eq!(back(&one(true)), [Read::Bool(true)]);
    assert_eq!(back(&one(false)), [Read::Bool(false)]);
    assert_eq!(back(&one(-1.5f32)), [Read::Float(-1.5)]);
    let text = |text, cut| [Read::Text { text, cut }];
    assert_eq!(back(&one("")), text("", false));
    assert_eq!(back(&one("grün")), text("grün", false));
}

/// Nothing is left out without a sign of it, and no character is cut in half.
#[test]
fn only_a_long_text_is_cut_and_says_so() {
    static LONG: &str = "aüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüü";
    for before in 0..MAX_VALUES {
        for after in 0..MAX_VALUES - before {
            let mut values = vec![u64::MAX.value(); before];
            values.push(LONG.value());
            values.extend(vec![i64::MIN.value(); after]);
            let values = Values::new(&values);
            assert!(values.as_bytes().len() <= ROOM);
            let back = back(values.as_bytes());
            assert_eq!(back.len(), before + 1 + after);
            assert!(
                back[..before]
                    .iter()
                    .all(|v| *v == Read::Unsigned(u64::MAX))
            );
            assert!(
                back[before + 1..]
                    .iter()
                    .all(|v| *v == Read::Signed(i64::MIN))
            );
            let Read::Text { text, cut: true } = back[before] else {
                panic!("{back:?}");
            };
            assert!(text.len() >= 8 && LONG.starts_with(text), "{text}");
        }
    }
    let all = Values::new(&[LONG.value(); MAX_VALUES]);
    assert_eq!(back(all.as_bytes()).len(), MAX_VALUES);
}

/// Whatever arrives, reading it ends, and never panics.
#[test]
fn noise_is_refused() {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    for length in 0..60 {
        for _ in 0..2000 {
            let bytes: Vec<u8> = (0..length).map(|_| noise()).collect();
            let values: Vec<_> = read_values(&bytes).collect();
            assert!(values.len() <= length);
            let wrong = values.iter().position(Result::is_err);
            assert!(wrong.is_none_or(|at| at + 1 == values.len()));
            if let Some(messages) = message::read(&bytes) {
                let used: usize = messages.map(|m| HEAD + m.values.len()).sum();
                assert_eq!(used, length);
            }
        }
    }
    assert!(read_values(&[0x09]).any(|v| v.is_err()));
    assert!(read_values(&[0x04, 1, 2, 3]).any(|v| v.is_err()));
    assert!(read_values(&[0x40, 1, 0xFF]).any(|v| v.is_err()));
}

#[test]
fn a_state_comes_back() {
    let state = State {
        build: *b"\x01\x02\x03\x04\x05\x06\x07\x08",
        next: 0x0102_0304,
        first: true,
    };
    assert_eq!(State::read(&state.to_bytes()), Some(state));
    let mut bytes = state.to_bytes();
    bytes[12] = 2;
    assert_eq!(State::read(&bytes), None);
    assert_eq!(State::read(&bytes[..12]), None);
}

/// Compares a small buffer with a simple list, with messages of all lengths, across its end.
#[test]
fn the_buffer_is_like_a_list() {
    const SIZE: usize = 256;
    let mut buffer = Buffer::<SIZE>::new();
    let mut list: VecDeque<(u32, Vec<u8>)> = VecDeque::new();
    let (mut seed, mut next, mut dropped) = (7u32, 0u32, 0);
    for step in 0..200_000u64 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let roll = seed >> 16;
        if roll % 5 < 3 {
            let values = vec![step as u8; roll as usize % (ROOM + 1)];
            let used: usize = list.iter().map(|(_, v)| HEAD + v.len()).sum();
            buffer.put(next as u16 ^ 0x5555, step, &values);
            if used + HEAD + values.len() <= SIZE {
                list.push_back((next, values));
            } else {
                dropped += 1;
            }
            next += 1;
        } else {
            let mut out = [0; PAYLOAD];
            let length = buffer.take(&mut out);
            let Some((number, values)) = list.pop_front() else {
                assert_eq!(length, 0);
                continue;
            };
            let messages: Vec<_> = message::read(&out[..length]).expect("whole").collect();
            let [
                Message {
                    number: n,
                    text,
                    values: v,
                    ..
                },
            ] = messages[..]
            else {
                panic!("{messages:?}");
            };
            assert_eq!((n, text), (number as u16, number as u16 ^ 0x5555));
            assert_eq!(v, values);
        }
        assert_eq!(buffer.oldest(), list.front().map_or(next, |(n, _)| *n));
    }
    // It went over the end of the short number, and was full often.
    assert!(next > 65_536 && dropped > 1000, "{next} {dropped}");
}

#[test]
fn a_message_that_does_not_fit_the_frame_stays() {
    let mut buffer = Buffer::<256>::new();
    buffer.put(1, 5, &[0; 20]);
    assert_eq!(buffer.take(&mut [0; 30]), 0);
    assert_eq!(buffer.oldest(), 0);
    assert_eq!(buffer.take(&mut [0; 31]), 31);
    assert_eq!(buffer.oldest(), 1);
}
