use std::vec::Vec;

use auris_link::Receiver;

use super::utc;
use crate::{Answer, MAX_ANSWER, Utc, What, is_in_image, request, requested};

const BUFFER: usize = MAX_ANSWER;

fn take<T>(bytes: &[u8], read: impl Fn(&auris_link::Frame) -> Option<T>) -> Option<T> {
    let mut receiver = Receiver::<BUFFER>::new();
    let mut found = None;
    for &byte in bytes {
        if let Some(frame) = receiver.take(byte) {
            assert_eq!(frame.number, 0x1234);
            found = read(&frame);
        }
    }
    found
}

#[test]
fn both_frames_arrive_as_they_were_sent() {
    let mut buffer = [0; MAX_ANSWER];
    for now in [
        Utc::from_millis(0),
        utc(2026, 12, 29, 14, 2),
        Utc::from_millis(u64::MAX),
    ] {
        let bytes = request(&mut buffer, 0x1234, now).unwrap().to_vec();
        assert_eq!(take(&bytes, requested), Some(now));
        assert_eq!(take(&bytes, Answer::read), None);
    }
    for what in [
        What::Wants,
        What::First,
        What::Corrected,
        What::Kept,
        What::Jumped,
        What::Refused,
    ] {
        let answer = Answer {
            what,
            before: None,
            now: Some(utc(2026, 12, 29, 14, 2)),
            within_ms: 1_000_000,
        };
        let bytes = answer.frame(&mut buffer, 0x1234).unwrap().to_vec();
        assert_eq!(take(&bytes, Answer::read), Some(answer));
        assert_eq!(take(&bytes, requested), None);
    }
}

#[test]
fn a_message_of_another_length_or_kind_is_none_of_them() {
    let mut buffer = [0; 64];
    for length in 0..40 {
        for kind in [crate::REQUEST, crate::ANSWER, 16, 144] {
            let message: Vec<u8> = (0..length).map(|_| 9).collect();
            let bytes = auris_link::encode(&mut buffer, kind, 0x1234, |to| to.put(&message));
            let bytes = bytes.unwrap().to_vec();
            let is_request = kind == crate::REQUEST && length == 8;
            assert_eq!(take(&bytes, requested).is_some(), is_request);
            // 9 is no answer.
            assert_eq!(take(&bytes, Answer::read), None);
        }
    }
}

#[test]
fn a_program_that_takes_the_time_has_a_mark() {
    let image = |parts: &[&[u8]]| is_in_image(&parts.concat());
    assert!(!image(&[b"abc", b"AurisClock", b"\x01AurisShell\x01"]));
    assert!(image(&[b"abc", &crate::OPEN, b"abc"]));
}

/// The command `time` prints this, and `auris time set` reads it.
#[test]
fn an_answer_is_a_line_too() {
    let utc = |millis| Some(Utc::from_millis(millis));
    let jumped = Answer {
        what: What::Jumped,
        before: utc(1_767_225_600_000),
        now: utc(1_767_229_200_000),
        within_ms: 1480,
    };
    let line = "jumped: from 1767225600000 to 1767229200000, within 1480 ms";
    assert_eq!(std::format!("{jumped}"), line);
    let first = Answer {
        what: What::First,
        before: None,
        now: utc(u64::MAX),
        within_ms: u32::MAX,
    };
    for answer in [jumped, first] {
        assert_eq!(Answer::parse(&std::format!("{answer}")), Some(answer));
    }
    for length in 0..line.len() {
        assert_eq!(Answer::parse(&line[..length]), None, "{length}");
    }
    for bad in [
        "leapt: from 1 to 2, within 3 ms",
        "first: from -1 to 2, within 3 ms",
        "first: from 1 to 2, within 4294967296 ms",
        "first: from 1 to 2, within 3 ms\nfirst: from 1 to 2, within 3 ms",
    ] {
        assert_eq!(Answer::parse(bad), None, "{bad}");
    }
}
