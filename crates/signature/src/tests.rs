//! The key and the signatures are the published examples in RFC 6979, appendix A.2.5.

use super::*;

const X: &str = "60FED4BA255A9D31C961EB74C6356D68C049B8923B61FA6CE669622E60F29FB6";
const Y: &str = "7903FE1008B8BC99A41AE9E95628BC64F2F1B20C2D7E9F5177A3C294D4462299";
const SAMPLE: [&str; 2] = [
    "EFD48B2AACB6A8FD1140DD9CD45E81D69D2C877B56AAF991C34D0EA84EAF3716",
    "F7CB1C942D657C41D436C7A1B6E29F65F3E900DBB9AFF4064DC4AB2F843ACDA8",
];
const TEST: [&str; 2] = [
    "F1ABB023518351CD71D881567B1EA663ED3EFCF6C5132B354F28D3B0B7D38367",
    "019F4113742A2B14BD25926B49C649155F267E60D3814B4C0CC84250E46F0083",
];
/// How many points the curve has. R and S must be smaller.
const ORDER: &str = "FFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551";

fn half(hex: &str) -> [u8; 32] {
    core::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
}

fn signature([r, s]: [&str; 2]) -> [u8; SIGNATURE_LEN] {
    let mut bytes = [0; SIGNATURE_LEN];
    bytes[..32].copy_from_slice(&half(r));
    bytes[32..].copy_from_slice(&half(s));
    bytes
}

fn key_bytes() -> [u8; PUBLIC_KEY_LEN] {
    let mut bytes = [4; PUBLIC_KEY_LEN];
    bytes[1..33].copy_from_slice(&half(X));
    bytes[33..].copy_from_slice(&half(Y));
    bytes
}

fn key() -> PublicKey {
    PublicKey::from_bytes(&key_bytes()).unwrap()
}

#[test]
fn accepts_the_published_signatures() {
    assert!(key().signed(b"sample", &signature(SAMPLE)));
    assert!(key().signed(b"test", &signature(TEST)));
}

#[test]
fn refuses_another_message() {
    for message in [&b"test"[..], b"Sample", b"sample ", b"sampl", b""] {
        assert!(!key().signed(message, &signature(SAMPLE)), "{message:?}");
    }
}

#[test]
fn refuses_a_change_of_any_bit() {
    let good = signature(SAMPLE);
    for bit in 0..SIGNATURE_LEN * 8 {
        let mut bad = good;
        bad[bit / 8] ^= 1 << (bit % 8);
        assert!(!key().signed(b"sample", &bad), "bit {bit}");
    }
}

#[test]
fn refuses_numbers_out_of_range() {
    let zero = "0000000000000000000000000000000000000000000000000000000000000000";
    for bad in [
        [zero, zero],
        [zero, SAMPLE[1]],
        [SAMPLE[0], zero],
        [ORDER, SAMPLE[1]],
        [SAMPLE[0], ORDER],
    ] {
        assert!(!key().signed(b"sample", &signature(bad)), "{bad:?}");
    }
}

#[test]
fn refuses_what_is_not_a_key() {
    let mut bytes = key_bytes();
    bytes[64] ^= 1;
    assert_eq!(PublicKey::from_bytes(&bytes), None, "not on the curve");
    let mut bytes = key_bytes();
    bytes[0] = 2;
    assert_eq!(PublicKey::from_bytes(&bytes), None, "wrong first byte");
    assert_eq!(PublicKey::from_bytes(&[0; PUBLIC_KEY_LEN]), None);
}

#[test]
fn refuses_the_signature_of_another_key() {
    // The base point of the curve: a valid public key, but not the one that signed.
    let mut bytes = [4; PUBLIC_KEY_LEN];
    bytes[1..33].copy_from_slice(&half(
        "6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296",
    ));
    bytes[33..].copy_from_slice(&half(
        "4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5",
    ));
    let other = PublicKey::from_bytes(&bytes).unwrap();
    assert!(!other.signed(b"sample", &signature(SAMPLE)));
}
