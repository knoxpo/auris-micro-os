//! From the code on the label to the record that the device checks it with. proposals/connect-label-keys.md says what
//! each step is, and why. **No outside expert has reviewed it.**

use auris_pairing::{CODE_RECORD, LabelCode};
use p256::{
    AffinePoint, EncodedPoint, ProjectivePoint, Scalar,
    elliptic_curve::sec1::{FromEncodedPoint, ToEncodedPoint},
};
use zeroize::Zeroizing;

use super::scrypt::scrypt;

/// How the code becomes the keys.
const VERSION: u8 = 1;
/// N = 2^16, r = 8 and p = 1, which need 64 MiB. An app takes nothing else.
pub const COST: [u8; 3] = [16, 8, 1];
/// Section 4 of RFC 9383.
const M: &str = "02886e2f97ace46e55ba9dd7242579f2993b64e16ef3dcab95afd497333d8fa12f";
const N: &str = "03d8bbd6c639c62937b04d997f38c3770719c629d7014d49a24b4f98baa1292b49";

pub type Record = Zeroizing<[u8; CODE_RECORD]>;

/// `None` if one of the numbers is zero. Then another salt is needed.
pub fn from_code(code: &LabelCode, cost: [u8; 3], salt: &[u8; 16]) -> Option<Record> {
    let mut password = Zeroizing::new(Vec::with_capacity(53));
    for part in [&code.characters()[..], b"auris app", b"auris device"] {
        password.extend((part.len() as u64).to_le_bytes());
        password.extend(part);
    }
    let mut output = Zeroizing::new([0; 80]);
    scrypt(&password, salt, cost, &mut *output);
    from_output(&output, cost, salt)
}

fn from_output(output: &[u8; 80], cost: [u8; 3], salt: &[u8; 16]) -> Option<Record> {
    let (w0, w1) = output.split_at(40);
    let (w0, w1) = (Zeroizing::new(reduced(w0)), Zeroizing::new(reduced(w1)));
    if *w0 == Scalar::ZERO || *w1 == Scalar::ZERO {
        return None;
    }
    let mut record = Zeroizing::new([0; CODE_RECORD]);
    let mut rest = &mut record[..];
    let mut put = |bytes: &[u8]| {
        let (to, after) = std::mem::take(&mut rest).split_at_mut(bytes.len());
        to.copy_from_slice(bytes);
        rest = after;
    };
    put(&[VERSION]);
    put(&cost);
    put(salt);
    put(&w0.to_bytes());
    for point in [
        ProjectivePoint::GENERATOR * *w1,
        fixed(M) * *w0,
        fixed(N) * *w0,
    ] {
        put(point.to_affine().to_encoded_point(false).as_bytes());
    }
    Some(record)
}

/// Modulo the order of P-256. The first byte is the highest.
fn reduced(half: &[u8]) -> Scalar {
    let next = |sum, byte: &u8| sum * Scalar::from(256u64) + Scalar::from(u64::from(*byte));
    half.iter().fold(Scalar::ZERO, next)
}

fn fixed(hex: &str) -> ProjectivePoint {
    let bytes: [u8; 33] = std::array::from_fn(|at| {
        u8::from_str_radix(&hex[2 * at..][..2], 16).expect("two hex digits")
    });
    let point = EncodedPoint::from_bytes(bytes).expect("the form of a point");
    let point = Option::<AffinePoint>::from(AffinePoint::from_encoded_point(&point));
    point.expect("a point of the curve").into()
}

#[cfg(test)]
pub mod tests {
    use std::collections::HashMap;

    use auris_pairing::CodeRecord;

    use super::*;

    fn bytes(hex: &str) -> Vec<u8> {
        let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        (0..hex.len()).step_by(2).map(byte).collect()
    }

    /// The 5 random bytes that give this code.
    pub fn code(text: &[u8]) -> LabelCode {
        let alphabet = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let place = |c: &u8| alphabet.iter().position(|a| a == c).unwrap() as u64;
        let bits = text.iter().fold(0, |bits, c| bits << 5 | place(c));
        let code = LabelCode::from_random(bits.to_be_bytes()[3..].try_into().unwrap()).unwrap();
        assert_eq!(code.characters(), text);
        code
    }

    /// The cases come from a second version in Python: label_keys.py.
    #[test]
    fn the_records_are_those_of_a_second_version() {
        let text = include_str!("../../tests/label_keys/label_keys.txt");
        let (mut codes, mut outputs) = (0, 0);
        for case in text.split("kind ").skip(1) {
            let (kind, lines) = case.split_once('\n').unwrap();
            let case: HashMap<_, _> = lines
                .lines()
                .map(|line| line.split_once(' ').unwrap())
                .map(|(name, hex)| (name, bytes(hex)))
                .collect();
            match &*bytes(kind) {
                b"code" => {
                    let (cost, salt) = (&case["cost"], &case["salt"]);
                    let (cost, salt) = (cost[..].try_into().unwrap(), salt[..].try_into().unwrap());
                    let record = from_code(&code(&case["code"]), cost, salt).unwrap();
                    assert_eq!(record[..], case["record"]);
                    assert!(CodeRecord::new(&record).is_some());
                    codes += 1;
                }
                b"output" => {
                    let output = case["output"][..].try_into().unwrap();
                    let record = from_output(output, COST, &[0; 16]);
                    assert_eq!(record.is_none(), case.contains_key("refused"));
                    if let Some(record) = record {
                        let rest = ["w0", "l", "w0_m", "w0_n"].map(|name| &case[name][..]);
                        assert_eq!(record[20..], rest.concat());
                    }
                    outputs += 1;
                }
                _ => {}
            }
        }
        assert_eq!((codes, outputs), (12, 27));
    }
}
