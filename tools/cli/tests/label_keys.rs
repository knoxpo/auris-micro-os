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

fn code(text: &str) -> &str {
    let good = text.len() == 8 && text.bytes().all(|c| ALPHABET.contains(&c));
    if good { text } else { "refused" }
}

fn from_typed(text: &str) -> String {
    let left_out = " \t\r\n\u{a0}\u{202f}-\u{2010}\u{2011}\u{2012}\u{2013}\u{2014}\u{2015}\u{2212}";
    let kept = text.chars().filter(|c| !left_out.contains(*c));
    code(&kept.collect::<String>().to_ascii_uppercase()).into()
}

fn from_scanned(text: &str) -> String {
    let form = text
        .strip_prefix("AURIS:")
        .and_then(|rest| rest.split_once(':'));
    match form {
        Some(("1", rest)) => code(rest).into(),
        Some((form, _))
            if !form.is_empty()
                && !form.starts_with('0')
                && form.bytes().all(|c| c.is_ascii_digit()) =>
        {
            "newer".into()
        }
        _ => "refused".into(),
    }
}

fn from_answer(answer: &[u8]) -> &'static str {
    match answer {
        [] => "refused",
        [0, 16, 8, 1, salt @ ..] if salt.len() == 16 => "taken",
        [0, exponent, r, p, salt @ ..]
            if salt.len() == 16 && (*exponent > 16 || *r > 8 || *p > 1) =>
        {
            "newer"
        }
        [0, ..] => "refused",
        _ => "newer",
    }
}

/// The result in the file: the code, or the one word that is there.
fn expected(case: &Case) -> String {
    // The kind, what goes in, and one result.
    assert_eq!(case.len(), 3);
    if let Some(code) = case.get("code") {
        return String::from_utf8(code.clone()).unwrap();
    }
    let mut words = ["taken", "newer", "refused"].into_iter();
    let word = words.find(|word| case.contains_key(*word)).unwrap();
    assert_eq!(case[word], [1]);
    word.into()
}

/// Typed and scanned text have rules of their own, and so has the first answer of a device. The rules here were
/// written from the page once more. The app has to give the same.
#[test]
fn typed_and_scanned_text_and_the_first_answer_follow_the_page() {
    let cases = fixed();
    let text = |case: &Case, name: &str| String::from_utf8(case[name].clone()).unwrap();
    for (kind, count) in [("typed", 23), ("scanned", 28), ("answer", 18)] {
        for case in of_kind(&cases, kind) {
            let result = match kind {
                "typed" => from_typed(&text(case, kind)),
                "scanned" => from_scanned(&text(case, kind)),
                _ => from_answer(&case[kind]).into(),
            };
            assert_eq!(result, expected(case), "{kind} {:?}", case[kind]);
        }
        assert_eq!(of_kind(&cases, kind).count(), count);
    }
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
