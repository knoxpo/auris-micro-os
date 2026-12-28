//! The code on the label. The expected codes come from a second version of the same rules in Python.

use std::collections::HashSet;

use auris_pairing::{DeviceId, LabelCode};

const CODES: [([u8; 5], &str); 6] = [
    ([0x4F, 0x5E, 0xBD, 0x55, 0xA2], "K7RM4XPC"),
    ([0x00, 0x00, 0x00, 0x00, 0x01], "AAAAAAAB"),
    ([0xFF, 0xFF, 0xFF, 0xFF, 0xFF], "99999999"),
    ([0x01, 0x23, 0x45, 0x67, 0x89], "AETWL36K"),
    ([0xFE, 0xDC, 0xBA, 0x98, 0x76], "95QMXGDY"),
    ([0x80, 0x00, 0x00, 0x00, 0x00], "SAAAAAAA"),
];

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn the_codes_are_those_of_a_second_version() {
    for (random, expected) in CODES {
        let code = LabelCode::from_random(random).unwrap();
        assert_eq!(text(code.characters()), expected);
        assert_eq!(
            text(&code.text()),
            format!("{}-{}", &expected[..4], &expected[4..])
        );
        assert_eq!(text(&code.qr()), format!("AURIS:1:{expected}"));
    }
}

/// The smallest QR code holds 25 of these characters, or 20 and 16 with more repair.
#[test]
fn every_character_can_occur_and_fits_a_qr_code() {
    let mut seen = HashSet::new();
    for n in 1..=255 {
        let code = LabelCode::from_random([n, n.wrapping_mul(7), n ^ 0x5A, n.rotate_left(3), n]);
        seen.extend(*code.unwrap().characters());
    }
    assert_eq!(seen.len(), 32);
    assert!(!seen.iter().any(|c| b"01OI".contains(c)));
    let allowed = |c: &u8| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b':';
    let qr = LabelCode::from_random(CODES[0].0).unwrap().qr();
    assert!(qr.len() <= 16 && qr.iter().all(allowed));
}

#[test]
fn zeros_are_not_random_and_nothing_shows_the_code() {
    assert_eq!(LabelCode::from_random([0; 5]), None);
    assert_eq!(DeviceId::from_random([0; 16]), None);
    let (random, code) = CODES[0];
    let shown = format!("{:?}", LabelCode::from_random(random));
    assert!(!shown.contains(&code[..4]) && !shown.contains(&code[4..]));
    let id = DeviceId::from_random([0xAB; 16]).unwrap();
    assert_eq!(id.bytes(), [0xAB; 16]);
    assert_eq!(format!("{id:?}"), "DeviceId(ab..)");
}
