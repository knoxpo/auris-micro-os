//! From the code on the label to what the device stores. `auris provision` does not make that yet, so these tests
//! check its test values: those of a second version in Python, against P-256 of the package that the device uses.
//! proposals/connect-label-keys.md has the rule. **No outside expert has reviewed it.**
//!
//! `scrypt` itself is not checked here, because no package for it is in the repository. `label_keys.js` does that.

use std::{collections::HashMap, process::Command};

use p256::{
    AffinePoint, EncodedPoint, ProjectivePoint, Scalar,
    elliptic_curve::sec1::{FromEncodedPoint, ToEncodedPoint},
};

const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Section 4 of RFC 9383.
const M: &str = "02886e2f97ace46e55ba9dd7242579f2993b64e16ef3dcab95afd497333d8fa12f";
const N: &str = "03d8bbd6c639c62937b04d997f38c3770719c629d7014d49a24b4f98baa1292b49";

type Case = HashMap<String, Vec<u8>>;

fn hex(text: &str) -> Vec<u8> {
    let byte = |at| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(byte).collect()
}

/// Each case begins with its kind.
fn read(text: &str) -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        let (name, value) = line.split_once(' ').unwrap();
        if name == "kind" {
            cases.push(Case::new());
        }
        let before = cases.last_mut().unwrap().insert(name.into(), hex(value));
        assert!(before.is_none(), "{name} is there twice");
    }
    cases
}

fn fixed() -> Vec<Case> {
    read(include_str!("label_keys/label_keys.txt"))
}

fn point(text: &str) -> ProjectivePoint {
    let point = EncodedPoint::from_bytes(hex(text)).unwrap();
    ProjectivePoint::from(AffinePoint::from_encoded_point(&point).unwrap())
}

fn bytes(point: ProjectivePoint) -> Vec<u8> {
    let point = point.to_affine().to_encoded_point(false);
    point.as_bytes().to_vec()
}

/// The first byte is the highest. Each step of the calculation is modulo the order.
fn reduced(half: &[u8]) -> Scalar {
    let next = |sum, byte: &u8| sum * Scalar::from(256u64) + Scalar::from(u64::from(*byte));
    half.iter().fold(Scalar::ZERO, next)
}

/// From the 80 bytes on. Gives whether they can be used.
fn check_output(case: &Case) -> bool {
    let (w0s, w1s) = case["output"].split_at(40);
    assert_eq!(w1s.len(), 40);
    let (w0, w1) = (reduced(w0s), reduced(w1s));
    if w0 == Scalar::ZERO || w1 == Scalar::ZERO {
        assert_eq!(case["refused"], [1]);
        assert!(!case.contains_key("w0") && !case.contains_key("l"));
        return false;
    }
    assert!(!case.contains_key("refused"));
    assert_eq!(case["w0"], w0.to_bytes().as_slice());
    assert_eq!(case["w1"], w1.to_bytes().as_slice());
    assert_eq!(case["l"], bytes(ProjectivePoint::GENERATOR * w1));
    assert_eq!(case["w0_m"], bytes(point(M) * w0));
    assert_eq!(case["w0_n"], bytes(point(N) * w0));
    true
}

fn check_code(case: &Case) {
    let code = &case["code"];
    assert!(code.len() == 8 && code.iter().all(|c| ALPHABET.contains(c)));
    assert_eq!(case["qr"], [b"AURIS:1:", &code[..]].concat());
    let part = |text: &[u8]| [&(text.len() as u64).to_le_bytes()[..], text].concat();
    let password = [part(code), part(b"auris app"), part(b"auris device")].concat();
    assert_eq!((password.len(), &case["password"]), (53, &password));
    assert_eq!((case["cost"].len(), case["salt"].len()), (3, 16));
    let parts = ["cost", "salt", "w0", "l", "w0_m", "w0_n"].map(|name| &case[name][..]);
    let record = [&[1][..], &parts.concat()].concat();
    assert_eq!((record.len(), &case["record"]), (247, &record));
    assert!(check_output(case));
}

fn of_kind<'a>(cases: &'a [Case], kind: &'a str) -> impl Iterator<Item = &'a Case> {
    cases
        .iter()
        .filter(move |case| case["kind"] == kind.as_bytes())
}

#[test]
fn the_fixed_values_are_right() {
    let cases = fixed();
    of_kind(&cases, "code").for_each(check_code);
    assert_eq!(of_kind(&cases, "code").count(), 12);
    let real = |case: &&Case| case["cost"] == [16, 8, 1];
    assert_eq!(of_kind(&cases, "code").filter(real).count(), 4);
    let used = of_kind(&cases, "output").filter(|case| check_output(case));
    // Nine have a zero, in w0, in w1 or in both.
    assert_eq!((used.count(), of_kind(&cases, "output").count()), (18, 27));
}

/// What a person types, or scans. The app has to give the same.
#[test]
fn what_a_person_types_is_a_code_or_refused() {
    let cases = fixed();
    let mut good = 0;
    for case in of_kind(&cases, "typed") {
        let typed = String::from_utf8(case["typed"].clone()).unwrap();
        assert_ne!(case.contains_key("code"), case.contains_key("refused"));
        if let Some(code) = case.get("code") {
            good += 1;
            assert!(code.len() == 8 && code.iter().all(|c| ALPHABET.contains(c)));
            let end = typed.strip_prefix("AURIS:1:").unwrap_or(&typed);
            let left = end.chars().filter(char::is_ascii_alphanumeric);
            assert_eq!(
                left.collect::<String>().to_ascii_uppercase().as_bytes(),
                code
            );
        }
    }
    assert_eq!((good, of_kind(&cases, "typed").count()), (9, 26));
}

/// With a cheap hash, because the one in Python takes over a minute with the real cost.
#[test]
fn random_cases_are_right() {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/label_keys/label_keys.py"
    );
    let mut command = Command::new("/usr/bin/python3");
    let output = command
        .args(["-I", script, "random", "20", "7"])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{error}");
    let cases = read(&String::from_utf8(output.stdout).unwrap());
    of_kind(&cases, "code").for_each(check_code);
    assert!(of_kind(&cases, "output").all(check_output));
    assert_eq!(cases.len(), 40);
}
