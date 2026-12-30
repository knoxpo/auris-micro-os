//! The app of a phone that knows the label code. Its side of SPAKE2+ is the package `spake2plus`, so that not both
//! sides are from us.

use spake2plus::{
    ConfirmV, Context, P256Sha256, Prover, ProverSecret, ShareV,
    rand_core::{Infallible, TryCryptoRng, TryRng},
};

/// The first byte of the proof with a share, and of the answer to it.
const SHARE: u8 = 1;
const CONFIRM: u8 = 2;
/// The step, the share and the confirmation of the device, and its ID.
const ANSWER: usize = 114;

/// The random number of the app for one proof. A test takes the same one each time.
#[derive(Clone, Copy)]
pub struct Number(pub [u8; 32]);

impl From<u8> for Number {
    fn from(byte: u8) -> Self {
        Self([byte; 32])
    }
}

impl TryRng for Number {
    type Error = Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        unreachable!()
    }
    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        unreachable!()
    }
    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), Infallible> {
        to.iter_mut()
            .zip(self.0.iter().cycle())
            .for_each(|(to, from)| *to = *from);
        Ok(())
    }
}
impl TryCryptoRng for Number {}

/// Everything that both sides have to agree on.
#[derive(Clone)]
pub struct Knows {
    pub w0: Vec<u8>,
    pub w1: Vec<u8>,
    pub hello: Vec<u8>,
    pub welcome: Vec<u8>,
    pub cost_and_salt: Vec<u8>,
}

impl Knows {
    /// `w0` and `w1` come from the label code and the salt of the device, as `proposals/connect-label-keys.md` says. This
    /// package cannot calculate them: it has no `scrypt`.
    pub fn new(w0: Vec<u8>, w1: Vec<u8>) -> Self {
        Self {
            w0,
            w1,
            hello: Vec::new(),
            welcome: Vec::new(),
            cost_and_salt: Vec::new(),
        }
    }

    /// The library wants the context at once, but the ID of the device comes only with its share. So the app begins once
    /// more then, with the same number. The share of the app does not depend on the context.
    fn begin<R>(
        &self,
        number: Number,
        device: &[u8],
        with: impl FnOnce(Prover<P256Sha256>, Vec<u8>) -> R,
    ) -> R {
        let code = [&[0; 8][..], &self.w0, &[0; 8], &self.w1].concat();
        let secret = ProverSecret::from_pbkdf_output(&code).unwrap();
        let mut context = b"auris label code 1: context\0".to_vec();
        for message in [&self.hello, &self.welcome] {
            context.extend((message.len() as u32).to_le_bytes());
            context.extend(message);
        }
        context.extend(&self.cost_and_salt);
        context.extend(device);
        let context = Context {
            context: &context,
            prover_id: b"auris app",
            verifier_id: b"auris device",
        };
        let (prover, share) = Prover::start(&secret, &context, &mut { number });
        with(prover, [&[SHARE], &share.as_bytes()[..]].concat())
    }

    /// The proof with the share.
    pub fn share(&self, number: impl Into<Number>) -> Vec<u8> {
        self.begin(number.into(), &[], |_, share| share)
    }

    /// The last proof, and the shared key. `None` if the answer of the device shows that it does not know the code, or that
    /// somebody has changed it or the ID of the device in it. It has 114 bytes, and nothing else will do.
    pub fn confirm(&self, number: impl Into<Number>, answer: &[u8]) -> Option<(Vec<u8>, [u8; 32])> {
        if answer.len() != ANSWER || answer[0] != SHARE {
            return None;
        }
        let share = ShareV::from_bytes(&answer[1..66]).ok()?;
        let confirm = ConfirmV::from_bytes(&answer[66..98]).ok()?;
        self.begin(number.into(), &answer[98..], |prover, _| {
            let (confirm, shared) = prover.receive(&share).ok()?.finish(&confirm).ok()?;
            let shared = shared.as_bytes()[..].try_into().unwrap();
            Some(([&[CONFIRM], &confirm.as_bytes()[..]].concat(), shared))
        })
    }
}
