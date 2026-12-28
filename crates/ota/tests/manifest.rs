//! The bytes of a manifest: one encoding for each, and nothing else is read.

mod common;

use auris_ota::{Boards, MAX_MANIFEST, Manifest};
use common::{encode, manifest};

/// Written by hand from the table in `manifest.rs`, so that the format cannot change unnoticed.
#[test]
fn the_bytes_are_the_documented_ones() {
    let m = Manifest {
        product: "lamp",
        boards: Boards::new(&[2, 300]).unwrap(),
        target: 0x3233_5345,
        size: 0x1000,
        sha256: [0xAB; 32],
        version: [1, 24, 256],
        epoch: 23,
        oldest_bootloader: 0,
        settings: 255,
        flash_layout: 1,
        release: 65_536,
        build: "ab12",
        key: 5,
    };
    let mut expected = vec![0xAE, 1, 1, 2, 0x64];
    expected.extend(b"lamp");
    expected.extend([3, 0x82, 2, 0x19, 0x01, 0x2C]);
    expected.extend([4, 0x1A, 0x32, 0x33, 0x53, 0x45, 5, 0x19, 0x10, 0x00]);
    expected.extend([6, 0x58, 32]);
    expected.extend([0xAB; 32]);
    expected.extend([7, 0x83, 1, 0x18, 24, 0x19, 0x01, 0x00]);
    expected.extend([8, 23, 9, 0, 10, 0x18, 255, 11, 1]);
    expected.extend([12, 0x1A, 0, 1, 0, 0, 13, 0x64]);
    expected.extend(b"ab12");
    expected.extend([14, 5]);
    assert_eq!(encode(&m), expected);
    assert_eq!(Manifest::decode(&expected), Some(m));
}

#[test]
fn the_longest_manifest_fits() {
    let text = "x".repeat(32);
    let m = Manifest {
        product: &text,
        boards: Boards::new(&[
            u16::MAX - 7,
            65529,
            65530,
            65531,
            65532,
            65533,
            65534,
            65535,
        ])
        .unwrap(),
        target: u32::MAX,
        size: u32::MAX,
        sha256: [0xFF; 32],
        version: [u16::MAX; 3],
        epoch: u32::MAX,
        oldest_bootloader: u32::MAX,
        settings: u32::MAX,
        flash_layout: u32::MAX,
        release: u32::MAX,
        build: &text,
        key: u32::MAX,
    };
    let bytes = encode(&m);
    assert!(bytes.len() <= MAX_MANIFEST);
    assert_eq!(Manifest::decode(&bytes), Some(m));
}

#[test]
fn texts_and_boards_have_limits() {
    let long = "x".repeat(33);
    for bad in ["", long.as_str(), "a b", "a\n", "\u{e9}"] {
        for m in [
            Manifest {
                product: bad,
                ..manifest(2)
            },
            Manifest {
                build: bad,
                ..manifest(2)
            },
        ] {
            assert_eq!(m.encode(&mut [0; MAX_MANIFEST]), None, "{bad:?}");
        }
    }
    for bad in [&[][..], &[2, 1], &[1, 1], &[1, 2, 3, 4, 5, 6, 7, 8, 9]] {
        assert_eq!(Boards::new(bad), None);
    }
}

/// Bytes of a manifest with one part replaced.
fn with(from: &[u8], to: &[u8]) -> Vec<u8> {
    let good = encode(&manifest(2));
    let at = good.windows(from.len()).position(|w| w == from).unwrap();
    [&good[..at], to, &good[at + from.len()..]].concat()
}

#[test]
fn anything_but_the_one_encoding_is_refused() {
    let good = encode(&manifest(2));
    // Epoch 2, bootloader 4, settings 1.
    let part = [8, 2, 9, 4, 10, 1];
    assert!(Manifest::decode(&with(&part, &part)).is_some());
    for (what, bad) in [
        ("another format version", with(&[0xAE, 1, 1], &[0xAE, 1, 2])),
        ("wrong order", with(&part, &[9, 4, 8, 2, 10, 1])),
        ("a key twice", with(&part, &[8, 2, 8, 2, 9, 4, 10, 1])),
        (
            "a key instead of the next",
            with(&part, &[8, 2, 8, 2, 10, 1]),
        ),
        ("a missing key", with(&part, &[8, 2, 10, 1])),
        (
            "one byte for a short number",
            with(&part, &[8, 0x18, 2, 9, 4, 10, 1]),
        ),
        (
            "two bytes for a short number",
            with(&part, &[8, 0x19, 0, 200, 9, 4, 10, 1]),
        ),
        (
            "four bytes for a short number",
            with(&part, &[8, 0x1A, 0, 0, 200, 0, 9, 4, 10, 1]),
        ),
        (
            "eight bytes",
            with(&part, &[8, 0x1B, 0, 0, 0, 1, 0, 0, 0, 0, 9, 4, 10, 1]),
        ),
        ("a negative number", with(&part, &[8, 0x22, 9, 4, 10, 1])),
        (
            "a text of open length",
            with(b"\x64lamp", b"\x7F\x64lamp\xFF"),
        ),
        ("a text that is no text", with(b"\x64lamp", b"\x44lamp")),
        ("a text that is not UTF-8", with(b"lamp", b"l\xFFmp")),
        (
            "board revisions out of order",
            with(&[0x82, 2, 3], &[0x82, 3, 2]),
        ),
        ("no board revision", with(&[0x82, 2, 3], &[0x80])),
        (
            "a board revision that is too large",
            with(&[0x82, 2, 3], &[0x82, 2, 0x1A, 0, 1, 0, 0]),
        ),
        (
            "nine board revisions",
            with(&[0x82, 2, 3], &[0x89, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "a version with two parts",
            with(&[0x83, 0, 2, 0], &[0x82, 0, 2]),
        ),
        ("a hash that is too short", with(&[0x58, 32], &[0x58, 31])),
        ("another count of keys", with(&[0xAE, 1, 1], &[0xAF, 1, 1])),
        ("a byte too many", [&good[..], &[0]].concat()),
        ("too long", vec![0xAE; MAX_MANIFEST + 1]),
    ] {
        assert_eq!(Manifest::decode(&bad), None, "{what}");
    }
    for length in 0..good.len() {
        assert_eq!(Manifest::decode(&good[..length]), None);
    }
}

/// Whatever can be read is written the same way again. So two different byte strings never mean
/// the same manifest.
#[test]
fn every_change_of_a_byte_is_refused_or_means_something_else() {
    let good = encode(&manifest(2));
    let original = Manifest::decode(&good).unwrap();
    let mut read = 0;
    for at in 0..good.len() {
        for value in 0..=255 {
            let mut bytes = good.clone();
            bytes[at] = value;
            if let Some(m) = Manifest::decode(&bytes) {
                read += 1;
                assert_eq!(encode(&m), bytes);
                assert_eq!(m == original, bytes == good);
            }
        }
    }
    // Most of them are other hashes.
    assert!(read > 32 * 256);
}
