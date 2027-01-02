use spake2plus::{
    ConfirmV, Context, P256Sha256, Prover, ProverSecret, ShareV,
    rand_core::{Infallible, TryCryptoRng, TryRng},
};

use super::*;

#[path = "../../tests/common/cases.rs"]
mod cases;
use cases::{Case, hex};

/// Appendix C of the RFC, the first case of the suite that is used here.
const CONTEXT: &[u8] = b"SPAKE2+-P256-SHA256-HKDF-SHA256-HMAC-SHA256 Test Vectors";
const RFC: &str = "\
w0 bb8e1bbcf3c48f62c08db243652ae55d3e5586053fca77102994f23ad95491b3
w1 7e945f34d78785b8a3ef44d0df5a1a97d6b3b460409a345ca7830387a74b1dba
l 04eb7c9db3d9a9eb1f8adab81b5794c1f13ae3e225efbe91ea487425854c7fc00f00bfedcbd09b2400142d40a14f2064ef31dfaa903b91d1faea7093d835966efd
x d1232c8e8693d02368976c174e2088851b8365d0d79a9eee709c6a05a2fad539
share_p 04ef3bd051bf78a2234ec0df197f7828060fe9856503579bb1733009042c15c0c1de127727f418b5966afadfdd95a6e4591d171056b333dab97a79c7193e341727
y 717a72348a182085109c8d3917d6c43d59b224dc6a7fc4f0483232fa6516d8b3
share_v 04c0f65da0d11927bdf5d560c69e1d7d939a05b0e88291887d679fcadea75810fb5cc1ca7494db39e82ff2f50665255d76173e09986ab46742c798a9a68437b048
confirm_p 926cc713504b9b4d76c9162ded04b5493e89109f6d89462cd33adc46fda27527
confirm_v 9747bcc4f8fe9f63defee53ac9b07876d907d55047e6ff2def2e7529089d3e68
shared 0c5f8ccd1413423a54f6c1fb26ff01534a87f893779c6e68666d772bfd91f3e7";

fn rfc() -> Case {
    cases::read(RFC).remove(0)
}

fn record(w0: &[u8], l: &[u8]) -> [u8; RECORD] {
    let w0_number = scalar(w0.try_into().unwrap()).unwrap();
    let times = |point: &[u8]| encode(&(ProjectivePoint::from(decode(point).unwrap()) * w0_number));
    [w0, l, &times(&M), &times(&N)].concat().try_into().unwrap()
}

/// The device up to its answer.
fn device(
    record: &[u8; RECORD],
    hash: Sha256,
    y: &[u8],
    share_p: &[u8],
) -> (Verifier, [Vec<u8>; 2]) {
    let mut device = Verifier::new();
    assert!(device.random(|to| {
        to.copy_from_slice(y);
        true
    }));
    device.begin(record, hash, share_p);
    for left in [2, 1, 0] {
        assert!(device.answer().is_none(), "{left} pieces are missing");
        assert!(device.calculate());
    }
    assert!(!device.calculate());
    let (share, confirm) = device.answer().unwrap();
    let answer = [share.to_vec(), confirm.to_vec()];
    assert!(device.answer().is_none());
    (device, answer)
}

fn rfc_device(share_p: &[u8]) -> (Verifier, [Vec<u8>; 2]) {
    let case = rfc();
    let record = record(case.get("w0"), case.get("l"));
    let hash = transcript(&[CONTEXT], b"client", b"server");
    device(&record, hash, case.get("y"), share_p)
}

#[test]
fn it_gives_the_values_of_the_rfc() {
    let case = rfc();
    let (mut device, [share_v, confirm_v]) = rfc_device(case.get("share_p"));
    assert_eq!(share_v, case.get("share_v"));
    assert_eq!(confirm_v, case.get("confirm_v"));
    let shared = device.confirm(case.get("confirm_p"), |shared| shared.to_vec());
    assert_eq!(shared.unwrap(), case.get("shared"));
}

#[test]
fn it_gives_the_same_as_a_second_version_in_python() {
    let all = cases::python(&["rfc", "200"]);
    assert_eq!(all.len(), 200);
    for case in all {
        let name = |name| case.get(name);
        // In two parts, which has to give the same as in one.
        let (start, end) = name("context").split_at(name("context").len() / 2);
        let hash = transcript(&[start, end], name("prover"), name("verifier"));
        let expected = case.array("record");
        assert_eq!(record(name("w0"), &expected[32..97]), expected);
        assert!(is_record(&expected));
        let (mut device, [share_v, confirm_v]) =
            device(&expected, hash, name("y"), name("share_p"));
        assert_eq!(share_v, name("share_v"));
        assert_eq!(confirm_v, name("confirm_v"));
        let shared = device.confirm(name("confirm_p"), |shared| shared.to_vec());
        assert_eq!(shared.unwrap(), name("shared"));
    }
}

/// Random numbers that are not random, for tests only.
struct Known(u64);
impl TryRng for Known {
    type Error = Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        Ok(self.try_next_u64()? as u32)
    }
    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        self.0 += 1;
        let hash = Sha256::digest(self.0.to_le_bytes());
        Ok(u64::from_le_bytes(*hash.first_chunk().unwrap()))
    }
    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), Infallible> {
        for part in to.chunks_mut(8) {
            part.copy_from_slice(&self.try_next_u64()?.to_le_bytes()[..part.len()]);
        }
        Ok(())
    }
}
impl TryCryptoRng for Known {}

/// The other side is the package `spake2plus`, on another version of P-256.
#[test]
fn both_sides_agree_if_the_phone_is_another_implementation() {
    let mut chance = Known(1);
    for round in 0..50 {
        let mut some = [0; 160];
        chance.try_fill_bytes(&mut some).unwrap();
        let secret = ProverSecret::<P256Sha256>::from_pbkdf_output(&some[..80]).unwrap();
        let stored = secret.verifier_record().to_bytes();
        let names = Context {
            context: &some[80..80 + round],
            prover_id: b"phone",
            verifier_id: b"device",
        };
        let (phone, share_p) = Prover::start(&secret, &names, &mut chance);
        let hash = transcript(&[names.context], names.prover_id, names.verifier_id);
        let record = record(&stored[..32], &stored[32..]);
        let mut y = [0; 32];
        chance.try_fill_bytes(&mut y).unwrap();
        let (mut device, [share_v, confirm_v]) = device(&record, hash, &y, share_p.as_bytes());
        let phone = phone.receive(&ShareV::from_bytes(&share_v).unwrap());
        // The phone checks the device first.
        let confirm_v = ConfirmV::from_bytes(&confirm_v).unwrap();
        let (confirm_p, shared) = phone.unwrap().finish(&confirm_v).unwrap();
        let ours = device.confirm(confirm_p.as_bytes(), |shared| *shared);
        assert_eq!(&ours.unwrap(), shared.as_bytes());
    }
}

const PRIME: &str = "ffffffff00000001000000000000000000000000ffffffffffffffffffffffff";
const ORDER: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";

/// Everything that is no point with both coordinates, or not on the curve.
fn bad_points() -> Vec<Vec<u8>> {
    let good = rfc().get("share_p").to_vec();
    // The identity, in the form of its own and as zeros.
    let mut bad = vec![
        vec![0],
        vec![0; 65],
        [&[4][..], &[0; 64]].concat(),
        vec![255; 65],
    ];
    bad.extend((0..=200).filter(|&n| n != 65).map(|n| vec![4; n]));
    bad.extend((0..=200).filter(|&n| n != 65).map(|n| {
        let long: Vec<_> = good.iter().copied().cycle().take(n).collect();
        long
    }));
    let with = |at: usize, value: &[u8]| {
        let mut point = good.clone();
        point[at..][..value.len()].copy_from_slice(value);
        point
    };
    bad.extend((0..=255).filter(|&tag| tag != 4).map(|tag| with(0, &[tag])));
    for at in [1, 33] {
        bad.extend([PRIME, ORDER].map(|number| with(at, &hex(number))));
        bad.push(with(at, &[0; 32]));
        bad.push(with(at, &[255; 32]));
    }
    // One changed bit always leaves this curve here, as this test shows.
    bad.extend((0..65 * 8).map(|bit| with(bit / 8, &[good[bit / 8] ^ 1 << (bit % 8)])));
    // With one coordinate, which other packages take.
    bad.extend([2, 3, 5].map(|tag| with(0, &[tag])[..33].to_vec()));
    bad
}

#[test]
fn no_bad_point_is_taken_and_no_answer_shows_it() {
    let case = rfc();
    let good_answer = rfc_device(case.get("share_p")).1;
    let bad = bad_points();
    assert!(bad.len() > 1_000);
    for share in &bad {
        assert!(decode(share).is_none(), "{share:?}");
    }
    // The whole way for some of each kind.
    for share in bad.iter().step_by(17).chain(&bad[..4]) {
        let (mut device, [share_v, confirm_v]) = rfc_device(share);
        assert_eq!(share_v, good_answer[0]);
        assert_ne!(confirm_v, good_answer[1]);
        assert_eq!(device.good, 0);
        // Also not with the confirmation that the device itself expects.
        let expected = device.confirm_p;
        assert_ne!(expected, [0; 32]);
        assert!(device.confirm(&expected, |_| ()).is_none());
    }
}

/// `(x, -y)` is a point too, and has to fail in the proof.
#[test]
fn another_point_gives_no_proof() {
    let case = rfc();
    let negative = -ProjectivePoint::from(decode(case.get("share_p")).unwrap());
    for share in [encode(&negative), encode(&ProjectivePoint::GENERATOR), M, N] {
        let (mut device, _) = rfc_device(&share);
        assert_eq!(device.good, 1);
        assert!(device.confirm(case.get("confirm_p"), |_| ()).is_none());
    }
}

/// Who sends `w0*M` makes `X - w0*M` the identity if his guess is right. All that he can calculate then has to
/// be wrong, and nothing else may differ from a wrong guess.
#[test]
fn the_share_of_a_guess_without_a_number_shows_nothing() {
    let case = rfc();
    let w0 = scalar(&case.array("w0")).unwrap();
    let w1 = scalar(&case.array("w1")).unwrap();
    let guess = |w0: Scalar| encode(&(ProjectivePoint::from(decode(&M).unwrap()) * w0));
    for (w0_guess, is_right) in [(w0, true), (w0 + Scalar::ONE, false)] {
        let share_p = guess(w0_guess);
        let (mut device, [share_v, confirm_v]) = rfc_device(&share_p);
        assert_eq!(share_v, case.get("share_v"));
        assert_eq!(device.good, u8::from(!is_right));
        let y_g = ProjectivePoint::from(decode(&share_v).unwrap())
            - ProjectivePoint::from(decode(&N).unwrap()) * w0_guess;
        let v = encode(&(y_g * w1));
        // What the identity could look like, and the point that stands in for it.
        for z in [
            vec![],
            vec![0],
            vec![0; 65],
            encode(&y_g).to_vec(),
            v.to_vec(),
        ] {
            let mut hash = transcript(&[CONTEXT], b"client", b"server");
            let w0 = case.get("w0");
            for part in [&share_p[..], &share_v, &z, &v, w0] {
                add(&mut hash, part);
            }
            let main: [u8; 32] = hash.finalize().into();
            let key_p = hkdf(&main, b"ConfirmationKeys", &[], 1);
            let key_v = hkdf(&main, b"ConfirmationKeys", &key_p, 2);
            assert_ne!(hmac(&key_v, &[&share_p])[..], confirm_v);
            assert_ne!(hmac(&key_p, &[&share_v]), device.confirm_p);
        }
        let expected = device.confirm_p;
        let result = device.confirm(&expected, |_| ());
        assert_eq!(result.is_none(), is_right);
    }
}

/// The work after it has to be the same too, so it goes on with another point.
#[test]
fn the_calculation_never_goes_on_with_the_identity() {
    let case = rfc();
    let record = record(case.get("w0"), case.get("l"));
    let w0_m = &record[32 + POINT..][..POINT];
    let mut device = Verifier::new();
    assert!(device.random(|to| {
        to.copy_from_slice(case.get("y"));
        true
    }));
    device.begin(&record, transcript(&[], b"", b""), w0_m);
    for _ in 0..2 {
        assert!(device.calculate());
        assert!(!bool::from(device.point.is_identity()));
    }
}

#[test]
fn a_generator_that_fails_gives_no_run() {
    let good = rfc().array::<32>("y");
    let mut device = Verifier::new();
    let mut try_with = |fill: &mut dyn FnMut(&mut [u8]) -> bool| {
        let is_there = device.random(fill);
        assert_eq!(is_there, device.step == Step::Random);
        assert!(is_there || is_clear(&device));
        is_there
    };
    // It says so, whatever it leaves.
    for left in [[0; 32], good] {
        assert!(!try_with(&mut |to| {
            to.copy_from_slice(&left);
            false
        }));
    }
    // It does not say so.
    let order: [u8; 32] = hex(ORDER).try_into().unwrap();
    for stuck in [[0; 32], [255; 32], order] {
        assert!(!try_with(&mut |to| {
            to.copy_from_slice(&stuck);
            true
        }));
    }
    // One that is too large is no failure yet.
    let mut numbers = [good, order].into_iter().rev();
    assert!(try_with(&mut |to| {
        to.copy_from_slice(&numbers.next().unwrap());
        true
    }));
    assert_eq!(device.y, good);
    // Without a number, no share is taken.
    device.wipe();
    let case = rfc();
    let record = record(case.get("w0"), case.get("l"));
    device.begin(&record, Sha256::new(), case.get("share_p"));
    assert!(is_clear(&device) && !device.calculate() && device.answer().is_none());
}

fn is_clear(device: &Verifier) -> bool {
    let point = device.point;
    device.step == Step::None
        && device.good == 0
        && [
            &device.record[..],
            &device.y,
            &device.share_p,
            &device.share_v,
            &device.confirm_p,
            &device.confirm_v,
            &device.shared,
        ]
        .iter()
        .all(|part| part.iter().all(|&byte| byte == 0))
        && bool::from(point.is_identity())
}

#[test]
fn nothing_is_left_however_far_it_came() {
    let case = rfc();
    let record = record(case.get("w0"), case.get("l"));
    let begin = || {
        let mut device = Verifier::new();
        assert!(device.random(|to| {
            to.copy_from_slice(case.get("y"));
            true
        }));
        assert!(!is_clear(&device));
        device
    };
    for pieces in 0..=3 {
        let mut device = begin();
        let hash = transcript(&[CONTEXT], b"client", b"server");
        device.begin(&record, hash, case.get("share_p"));
        for _ in 0..pieces {
            assert!(device.calculate());
        }
        if pieces == 3 {
            // What the calculation needed is gone before the answer leaves.
            assert_eq!((device.record, device.y), ([0; RECORD], [0; 32]));
            assert!(bool::from(device.point.is_identity()));
        }
        assert!(!is_clear(&device));
        let mut other = case.array::<32>("confirm_p");
        other[31] ^= 1;
        // Also the right one is too early here, because the answer has not left.
        let confirm = if pieces == 3 {
            case.array("confirm_p")
        } else {
            other
        };
        assert!(device.confirm(&confirm, |_| ()).is_none());
        assert!(is_clear(&device), "{pieces}");
    }
    let (mut device, _) = rfc_device(case.get("share_p"));
    assert!(device.confirm(case.get("confirm_p"), |_| ()).is_some());
    assert!(is_clear(&device));
    assert!(device.confirm(case.get("confirm_p"), |_| ()).is_none());
    // And not before the end of the run either.
    assert!(device.confirm(&[0; 32], |_| ()).is_none());
}

#[test]
fn only_the_whole_confirmation_is_right() {
    let case = rfc();
    let right = case.get("confirm_p").to_vec();
    let mut wrong: Vec<_> = (0..256)
        .map(|bit| {
            let mut wrong = right.clone();
            wrong[bit / 8] ^= 1 << (bit % 8);
            wrong
        })
        .collect();
    wrong.extend((0..32).map(|n| right[..n].to_vec()));
    wrong.push([&right[..], &[0]].concat());
    wrong.push(case.get("confirm_v").to_vec());
    wrong.push(vec![0; 32]);
    for wrong in wrong {
        // Only what counts for the last step.
        let mut device = Verifier::new();
        device.step = Step::Confirm;
        device.good = 1;
        device.confirm_p = case.array("confirm_p");
        assert!(device.confirm(&wrong, |_| ()).is_none(), "{wrong:?}");
    }
}

#[test]
fn a_record_has_a_number_and_three_points() {
    let case = rfc();
    let good = record(case.get("w0"), case.get("l"));
    assert!(is_record(&good));
    for w0 in [[0; 32], [255; 32], hex(ORDER).try_into().unwrap()] {
        let mut bad = good;
        bad[..32].copy_from_slice(&w0);
        assert!(!is_record(&bad));
    }
    for point in 0..3 {
        for at in [0, 1, 64] {
            let mut bad = good;
            bad[32 + point * POINT + at] ^= 1;
            assert!(!is_record(&bad), "{point} {at}");
        }
    }
}

/// RFC 4231, cases 1, 2 and 3, and RFC 5869, case 3, which has no salt and no name.
#[test]
fn hmac_and_hkdf_give_the_published_values() {
    let expect = |found: [u8; 32], value: &str| assert_eq!(found[..], hex(value));
    expect(
        hmac(&[0x0B; 20], &[b"Hi ", b"There"]),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
    );
    expect(
        hmac(b"Jefe", &[b"what do ya want ", b"for nothing?"]),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
    );
    expect(
        hmac(&[0xAA; 20], &[&[0xDD; 50]]),
        "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
    );
    let key = hmac(&[], &[&[0x0B; 22]]);
    let first = hmac(&key, &[&[1]]);
    expect(
        first,
        "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d",
    );
    let second = hmac(&key, &[&first, &[2]]);
    assert_eq!(second[..10], hex("9d201395faa4b61a96c8"));
}
