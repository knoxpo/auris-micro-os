//! The device side of SPAKE2+, RFC 9383, for the suite P256-SHA256-HKDF-SHA256-HMAC-SHA256: the calculation
//! and its secrets. It knows no flash, no time and no phone. `code.rs` has the rules around it.
//!
//! **No outside expert has reviewed this code.** The names are those of the RFC: `w0` and `L` stand for the
//! code, `M` and `N` are fixed points, `y` is the secret number of the device, and the phone is the prover.
//!
//! The RFC says that a point which is not on the curve, and a result that is the identity, end the run. Here
//! the run is lost from then on, but goes on to its end with other numbers, so that nobody can see from outside
//! which of the failures it was.

use core::hint::black_box;

use p256::{
    AffinePoint, EncodedPoint, ProjectivePoint, Scalar,
    elliptic_curve::{
        PrimeField,
        group::Group,
        sec1::{FromEncodedPoint, ToEncodedPoint},
        subtle::{Choice, ConditionallySelectable, ConstantTimeEq},
    },
};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

/// A point with both coordinates, as the RFC wants it: `04`, x, y.
pub(crate) const POINT: usize = 65;
/// `w0`, `L`, `w0*M` and `w0*N`.
pub(crate) const RECORD: usize = 32 + 3 * POINT;

/// Section 4 of the RFC, with both coordinates.
const M: [u8; POINT] = [
    0x04, 0x88, 0x6e, 0x2f, 0x97, 0xac, 0xe4, 0x6e, 0x55, 0xba, 0x9d, 0xd7, 0x24, 0x25, 0x79, 0xf2,
    0x99, 0x3b, 0x64, 0xe1, 0x6e, 0xf3, 0xdc, 0xab, 0x95, 0xaf, 0xd4, 0x97, 0x33, 0x3d, 0x8f, 0xa1,
    0x2f, 0x5f, 0xf3, 0x55, 0x16, 0x3e, 0x43, 0xce, 0x22, 0x4e, 0x0b, 0x0e, 0x65, 0xff, 0x02, 0xac,
    0x8e, 0x5c, 0x7b, 0xe0, 0x94, 0x19, 0xc7, 0x85, 0xe0, 0xca, 0x54, 0x7d, 0x55, 0xa1, 0x2e, 0x2d,
    0x20,
];
const N: [u8; POINT] = [
    0x04, 0xd8, 0xbb, 0xd6, 0xc6, 0x39, 0xc6, 0x29, 0x37, 0xb0, 0x4d, 0x99, 0x7f, 0x38, 0xc3, 0x77,
    0x07, 0x19, 0xc6, 0x29, 0xd7, 0x01, 0x4d, 0x49, 0xa2, 0x4b, 0x4f, 0x98, 0xba, 0xa1, 0x29, 0x2b,
    0x49, 0x07, 0xd6, 0x0a, 0xa6, 0xbf, 0xad, 0xe4, 0x50, 0x08, 0xa6, 0x36, 0x33, 0x7f, 0x51, 0x68,
    0xc6, 0x4d, 0x9b, 0xd3, 0x60, 0x34, 0x80, 0x8c, 0xd5, 0x64, 0x49, 0x0b, 0x1e, 0x65, 0x6e, 0xdb,
    0xe7,
];

/// More stack than anything needs that runs in [`apart`], with the registers of an interrupted thread. On the ESP32
/// that is 4,120 bytes at most. `pairing-test` in the emulator checks that nothing is left.
const USED_STACK: usize = 5 * 1024;

/// Runs `work` in a frame of its own, and then clears the stack that it used, so that no secret stays there.
pub(crate) fn apart<R>(work: impl FnOnce() -> R) -> R {
    #[inline(never)]
    fn call<R>(work: impl FnOnce() -> R) -> R {
        work()
    }
    #[inline(never)]
    fn clear() {
        let mut stack = [0u32; USED_STACK / 4];
        stack.zeroize();
        black_box(&stack);
    }
    let result = call(work);
    clear();
    result
}

/// The start of the transcript, up to `M` and `N`. Nothing in it is secret. `context` comes in parts, so that
/// it needs no memory of its own.
pub(crate) fn transcript(context: &[&[u8]], prover: &[u8], verifier: &[u8]) -> Sha256 {
    let mut hash = Sha256::new();
    let length: usize = context.iter().map(|part| part.len()).sum();
    hash.update((length as u64).to_le_bytes());
    context.iter().for_each(|part| hash.update(part));
    for part in [prover, verifier, &M, &N] {
        add(&mut hash, part);
    }
    hash
}

/// Each part has its length in front.
fn add(hash: &mut Sha256, part: &[u8]) {
    hash.update((part.len() as u64).to_le_bytes());
    hash.update(part);
}

/// HMAC-SHA-256 of RFC 2104, for keys up to 64 bytes.
fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let begin = |pad: u8| {
        let block: [u8; 64] = core::array::from_fn(|n| key.get(n).unwrap_or(&0) ^ pad);
        Sha256::new_with_prefix(block)
    };
    let mut inner = begin(0x36);
    parts.iter().for_each(|part| inner.update(part));
    begin(0x5C).chain_update(inner.finalize()).finalize().into()
}

/// HKDF-SHA-256 of RFC 5869 without a salt, as the RFC of SPAKE2+ uses it. Gives the block with this number,
/// from 1, of the output. `before` is the block in front of it, and empty for the first.
fn hkdf(from: &[u8; 32], name: &[u8], before: &[u8], number: u8) -> [u8; 32] {
    let key = hmac(&[], &[from]);
    hmac(&key, &[before, name, &[number]])
}

/// A key for one purpose, from the shared key of the proof.
pub(crate) fn derive(shared: &[u8; 32], name: &[u8]) -> [u8; 32] {
    hkdf(shared, name, &[], 1)
}

/// Only a point on the curve, with both coordinates. The identity has no such form. P-256 has no small
/// subgroups, so no more has to be checked.
fn decode(bytes: &[u8]) -> Option<AffinePoint> {
    if bytes.len() != POINT || bytes[0] != 4 {
        return None;
    }
    let point = EncodedPoint::from_bytes(bytes).ok()?;
    AffinePoint::from_encoded_point(&point).into()
}

/// Not for the identity, which would leave zeros.
fn encode(point: &ProjectivePoint) -> [u8; POINT] {
    let point = point.to_affine().to_encoded_point(false);
    let mut bytes = [0; POINT];
    if let Some(from) = point.as_bytes().first_chunk() {
        bytes = *from;
    }
    bytes
}

/// A number from 1 to the order of the curve minus 1.
fn scalar(bytes: &[u8; 32]) -> Option<Scalar> {
    let scalar: Option<Scalar> = Scalar::from_repr((*bytes).into()).into();
    scalar.filter(|scalar| !bool::from(scalar.ct_eq(&Scalar::ZERO)))
}

fn parts(record: &[u8; RECORD]) -> (&[u8; 32], [&[u8]; 3]) {
    let (w0, points) = record.split_first_chunk().expect("it is longer");
    let point = |n: usize| &points[n * POINT..][..POINT];
    (w0, [point(0), point(1), point(2)])
}

/// Whether a proof can be calculated with this. That `L`, `w0*M` and `w0*N` belong together is not checked. If
/// they do not, no proof is ever right.
pub(crate) fn is_record(record: &[u8; RECORD]) -> bool {
    apart(|| {
        let (w0, points) = parts(record);
        scalar(w0).is_some() && points.iter().all(|point| decode(point).is_some())
    })
}

/// What comes next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// There is no proof, and nothing secret here.
    None,
    /// `y` is there, but no share.
    Random,
    /// The three pieces of the calculation.
    Shares,
    First,
    Second,
    /// The answer may go out.
    Answer,
    /// It is out, so the confirmation of the phone may come.
    Confirm,
}

/// One run, in one place of memory from its start to its end. It is never moved while it has secrets, because
/// that would leave a copy.
pub(crate) struct Verifier {
    step: Step,
    /// 1 as long as nothing was wrong.
    good: u8,
    record: [u8; RECORD],
    y: [u8; 32],
    share_p: [u8; POINT],
    share_v: [u8; POINT],
    /// Up to both shares, so without a secret.
    transcript: Sha256,
    /// First `X - w0*M`, then `Z`.
    point: ProjectivePoint,
    confirm_p: [u8; 32],
    confirm_v: [u8; 32],
    shared: [u8; 32],
}

impl Verifier {
    pub fn new() -> Self {
        Self {
            step: Step::None,
            good: 0,
            record: [0; RECORD],
            y: [0; 32],
            share_p: [0; POINT],
            share_v: [0; POINT],
            transcript: Sha256::new(),
            point: ProjectivePoint::IDENTITY,
            confirm_p: [0; 32],
            confirm_v: [0; 32],
            shared: [0; 32],
        }
    }

    pub fn wipe(&mut self) {
        self.step = Step::None;
        self.good = 0;
        self.record.zeroize();
        self.point.zeroize();
        self.share_p.zeroize();
        self.share_v.zeroize();
        for secret in [
            &mut self.y,
            &mut self.confirm_p,
            &mut self.confirm_v,
            &mut self.shared,
        ] {
            secret.zeroize();
        }
    }

    /// Gets the secret number of the device. `false` if the generator says that it failed, or if what it gives
    /// cannot be right. All zeros is what one leaves that failed, and with those, the share would show `w0*N`.
    pub fn random(&mut self, mut fill: impl FnMut(&mut [u8]) -> bool) -> bool {
        self.wipe();
        // One number in about 4 billion is too large.
        for _ in 0..3 {
            if !fill(&mut self.y) {
                break;
            }
            let y = &self.y;
            if apart(|| scalar(y).is_some()) {
                self.step = Step::Random;
                return true;
            }
        }
        self.wipe();
        false
    }

    /// Takes the share of the phone. **Its try has to be counted already.** Nothing is calculated or said yet.
    pub fn begin(&mut self, record: &[u8; RECORD], transcript: Sha256, share_p: &[u8]) {
        if self.step != Step::Random {
            return self.wipe();
        }
        self.record = *record;
        self.transcript = transcript;
        if let Ok(share_p) = share_p.try_into() {
            self.share_p = share_p;
        }
        self.good = 1;
        self.step = Step::Shares;
    }

    /// Calculates one of the three pieces. `false` if there is nothing left to calculate.
    pub fn calculate(&mut self) -> bool {
        let piece = match self.step {
            Step::Shares => Self::shares,
            Step::First => Self::first,
            Step::Second => Self::second,
            _ => return false,
        };
        apart(|| piece(self));
        true
    }

    /// `y` was checked in [`Verifier::random`].
    fn y(&self) -> Scalar {
        scalar(&self.y).unwrap_or(Scalar::ONE)
    }

    /// `Y = y*P + w0*N` and `X - w0*M`.
    fn shares(&mut self) {
        let (_, [_, w0_m, w0_n]) = parts(&self.record);
        let points = [&self.share_p, w0_m, w0_n].map(decode);
        let mut good = Choice::from(points.iter().all(|point| point.is_some()) as u8);
        let [share_p, w0_m, w0_n] = points.map(|p| p.unwrap_or(AffinePoint::GENERATOR));

        let share_v = ProjectivePoint::GENERATOR * self.y() + w0_n;
        self.share_v = encode(&share_v);
        add(&mut self.transcript, &self.share_p);
        add(&mut self.transcript, &self.share_v);

        // The identity here means that the phone sent `w0*M`, so its guess of the code is right. It gets the
        // same answer as for a wrong guess.
        let point = ProjectivePoint::from(share_p) - w0_m;
        let nothing = point.is_identity();
        good &= !nothing;
        let other = ProjectivePoint::GENERATOR;
        self.point = ProjectivePoint::conditional_select(&point, &other, nothing);
        self.good &= good.unwrap_u8();
        self.step = Step::First;
    }

    /// `Z = y*(X - w0*M)`.
    fn first(&mut self) {
        self.point *= self.y();
        self.step = Step::Second;
    }

    /// `V = y*L`, and all keys. Afterwards only the shared key and the two confirmations are left.
    fn second(&mut self) {
        let (w0, [l, ..]) = parts(&self.record);
        let l = decode(l).unwrap_or(AffinePoint::GENERATOR);
        let v = ProjectivePoint::from(l) * self.y();
        // If something was wrong, `y` in place of `w0` makes an answer that nobody can calculate, also not with
        // the right code.
        let good = Choice::from(self.good);
        let last: [u8; 32] =
            core::array::from_fn(|n| u8::conditional_select(&self.y[n], &w0[n], good));
        let mut transcript = self.transcript.clone();
        add(&mut transcript, &encode(&self.point));
        add(&mut transcript, &encode(&v));
        add(&mut transcript, &last);
        let main: [u8; 32] = transcript.finalize().into();

        let name = b"ConfirmationKeys";
        let key_p = hkdf(&main, name, &[], 1);
        let key_v = hkdf(&main, name, &key_p, 2);
        let confirm_p = hmac(&key_p, &[&self.share_v]);
        let confirm_v = hmac(&key_v, &[&self.share_p]);
        let shared = hkdf(&main, b"SharedKey", &[], 1);
        let share_v = self.share_v;
        let good = self.good;
        self.wipe();
        self.good = good;
        self.share_v = share_v;
        self.confirm_p = confirm_p;
        self.confirm_v = confirm_v;
        self.shared = shared;
        self.step = Step::Answer;
    }

    /// `shareV` and `confirmV`, once.
    pub fn answer(&mut self) -> Option<(&[u8; POINT], &[u8; 32])> {
        if self.step != Step::Answer {
            return None;
        }
        self.step = Step::Confirm;
        Some((&self.share_v, &self.confirm_v))
    }

    /// Whether `confirmP` is right. Only then `with` gets the shared key. The run is over in each case.
    pub fn confirm<R>(&mut self, confirm_p: &[u8], with: impl FnOnce(&[u8; 32]) -> R) -> Option<R> {
        let same = self.confirm_p[..].ct_eq(confirm_p) & Choice::from(self.good);
        let right = self.step == Step::Confirm && bool::from(same);
        let result = right.then(|| with(&self.shared));
        self.wipe();
        result
    }
}

impl Drop for Verifier {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[cfg(test)]
mod tests;
