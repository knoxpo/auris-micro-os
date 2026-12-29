//! The shell of a release. It answers nobody who has not signed in, and runs only what is signed.
//!
//! No outside expert has reviewed this.

use core::{any::Any, cmp::Ordering};

use auris_link::Input;

use crate::{
    commands::{Device, Groups},
    mark::{self, Kind},
    message::{
        ADDRESS_LEN, MAX_LINE, MAX_NAME, RANDOM_LEN, Refusal, Reply, Request, SIGNATURE_LEN, State,
    },
    out::{Send, frame},
    program::Commands,
    shell::Core,
};

/// No command of a session starts later than this many microseconds after it was opened, and nothing makes it
/// longer. A command that was signed and did not arrive is still good in that time, whoever sends it then.
pub const LONGEST_SESSION: u64 = 60 * 1_000_000;

/// What starts everything that is signed for a shell. An update signs a manifest, and none starts like this:
/// the first byte of a manifest is 0xAE. So a signature for one is none for the other.
const FIRST: &[u8; 16] = b"Auris shell, v1\n";

/// What a shell with signatures needs from the chip, beside what the commands need.
pub trait Guard: Device {
    /// New random bytes that nobody can guess. None if there is no noise source for them.
    fn random(&mut self) -> Option<[u8; RANDOM_LEN]>;
    /// The one that the factory gave to this chip.
    fn address(&mut self) -> [u8; ADDRESS_LEN];
    /// Whether the owner of the key with this ID has signed exactly this message. False if there is no such
    /// key.
    fn is_signed(&mut self, key: u32, message: &[u8], signature: &[u8; SIGNATURE_LEN]) -> bool;
    /// Waits for a second, after a signature that was wrong.
    fn rest(&mut self);
}

/// What the computer signs, to sign in or to run a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToSign<'a> {
    /// The ID of the key.
    pub key: u32,
    pub address: &'a [u8; ADDRESS_LEN],
    pub random: &'a [u8; RANDOM_LEN],
    pub session: u32,
    /// That of the frame.
    pub number: u16,
    /// That of the program.
    pub name: &'a str,
    /// The line to run. None to sign in.
    pub line: Option<&'a str>,
}

/// Room for the longest [`ToSign`].
pub const MAX_TO_SIGN: usize =
    FIRST.len() + 1 + 4 + ADDRESS_LEN + RANDOM_LEN + 4 + 2 + 1 + MAX_NAME + MAX_LINE;

impl ToSign<'_> {
    /// The bytes that are signed: a fixed text, 1 to sign in and 2 to run a line, the ID of the key, the
    /// address, the random bytes, the session, the number, the length of the name, the name, and the line.
    ///
    /// None if the name or the line is too long.
    pub fn write<'b>(&self, to: &'b mut [u8; MAX_TO_SIGN]) -> Option<&'b [u8]> {
        if self.name.len() > MAX_NAME {
            return None;
        }
        let mut at = 0;
        for part in [
            &FIRST[..],
            &[1 + u8::from(self.line.is_some())],
            &self.key.to_le_bytes(),
            self.address,
            self.random,
            &self.session.to_le_bytes(),
            &self.number.to_le_bytes(),
            &[self.name.len() as u8],
            self.name.as_bytes(),
            self.line.unwrap_or_default().as_bytes(),
        ] {
            to.get_mut(at..at + part.len())?.copy_from_slice(part);
            at += part.len();
        }
        Some(&to[..at])
    }
}

/// Like [`Shell`](crate::Shell), for a release. It has no plain prompt, because a terminal cannot sign.
pub struct SignedShell {
    core: Core,
    session: Option<Session>,
}

struct Session {
    number: u32,
    random: [u8; RANDOM_LEN],
    /// Who has signed in.
    key: Option<u32>,
    address: [u8; ADDRESS_LEN],
    /// The time of the device.
    opened: u64,
}

impl SignedShell {
    /// # Panics
    /// As [`Shell::new`](crate::Shell::new).
    pub fn new(name: &'static str, groups: Groups, commands: &'static Commands) -> Self {
        mark::leave(Kind::Signed);
        Self {
            core: Core::new(name, groups, commands),
            session: None,
        }
    }

    /// As [`Shell::take`](crate::Shell::take).
    pub fn take(&mut self, input: &Input, cx: &dyn Any, device: &mut dyn Guard, send: Send) {
        let Input::Frame(received) = input else {
            return;
        };
        let Some(request) = Request::read_signed(received) else {
            return;
        };
        let number = received.number;
        let answer = self.answer(request, number, cx, device, send);
        frame(answer.kind(), number, &|to| answer.write(to), send);
        if answer == Reply::Refused(Refusal::Signature) {
            device.rest();
        }
        self.core.restart_if_asked(device);
    }

    fn answer(
        &mut self,
        request: Request,
        number: u16,
        cx: &dyn Any,
        device: &mut dyn Guard,
        send: Send,
    ) -> Reply<'_> {
        match request {
            Request::Open { session } => self.open(session, device),
            Request::SignIn {
                session,
                key,
                signature,
            } => match self.sign_in(session, number, key, signature, device) {
                Ok(()) => Reply::SignedIn {
                    commands: self.core.count(),
                },
                Err(refusal) => Reply::Refused(refusal),
            },
            Request::List { command } => match &self.session {
                Some(session) if session.key.is_some() && !session.is_over(device) => {
                    self.core.describe(command.into())
                }
                _ => Reply::Refused(Refusal::NotSignedIn),
            },
            Request::Run { .. } => Reply::Refused(Refusal::NotSignedIn),
            Request::SignedRun {
                session,
                signature,
                line,
            } => match self.run(session, number, line, signature, cx, device, send) {
                Ok(()) => self.core.end(),
                Err(refusal) => Reply::Refused(refusal),
            },
        }
    }

    /// The same session once more gets the same random bytes: the first answer may have got lost.
    fn open(&mut self, number: u32, device: &mut dyn Guard) -> Reply<'_> {
        let goes_on = |s: &Session| s.number == number && !s.is_over(device);
        if !self.session.as_ref().is_some_and(goes_on) {
            // Nobody can go on in the old one, also if this fails.
            self.session = None;
            self.core.forget();
            let Some(random) = device.random() else {
                return Reply::Refused(Refusal::NoRandom);
            };
            self.session = Some(Session {
                number,
                random,
                key: None,
                address: device.address(),
                opened: device.uptime(),
            });
        }
        let Some(session) = &self.session else {
            return Reply::Refused(Refusal::NoSession);
        };
        let (version, state) = device.version().unwrap_or(([0; 3], State::Unknown));
        Reply::Locked {
            session: number,
            version,
            state,
            address: &session.address,
            random: &session.random,
            name: self.core.name(),
        }
    }

    fn sign_in(
        &mut self,
        session: u32,
        number: u16,
        key: u32,
        signature: &[u8; SIGNATURE_LEN],
        device: &mut dyn Guard,
    ) -> Result<(), Refusal> {
        let name = self.core.name();
        let goes_on = |s: &&mut Session| s.number == session && !s.is_over(device);
        let Some(open) = self.session.as_mut().filter(goes_on) else {
            return Err(Refusal::NoSession);
        };
        // The first answer may have got lost. This needs no second check, which takes time. A session
        // belongs to one key, so nobody can make the device check two recorded signatures in turn.
        if let Some(signed_in) = open.key {
            return (signed_in == key).then_some(()).ok_or(Refusal::Signature);
        }
        open.check(number, key, name, None, signature, device)?;
        open.key = Some(key);
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "all of them are different things"
    )]
    fn run(
        &mut self,
        session: u32,
        number: u16,
        line: &str,
        signature: &[u8; SIGNATURE_LEN],
        cx: &dyn Any,
        device: &mut dyn Guard,
        send: Send,
    ) -> Result<(), Refusal> {
        let name = self.core.name();
        let Some(open) = self.session.as_ref().filter(|s| s.number == session) else {
            return Err(Refusal::NoSession);
        };
        let key = open.key.ok_or(Refusal::NotSignedIn)?;
        // Before the check, which takes time. What was recorded gets the end of the last command at most.
        // The numbers do not start again after the highest one, or a recorded command could run again. The
        // computer needs a new session then.
        if let Some(last) = self.core.last() {
            match number.cmp(&last) {
                Ordering::Equal => return Ok(()),
                Ordering::Less => return Err(Refusal::TooLate),
                Ordering::Greater => {}
            }
        }
        // Only here, because the last command may have taken longer than that, and somebody asks for its end.
        if open.is_over(device) {
            return Err(Refusal::NoSession);
        }
        open.check(number, key, name, Some(line), signature, device)?;
        // The number is used up, whatever happens. So a recorded line costs one check at most.
        if let Err(refusal) = self.core.run(number, line, cx, device, send) {
            self.core.keep_refusal(number, refusal);
        }
        Ok(())
    }
}

impl Session {
    fn is_over(&self, device: &mut dyn Guard) -> bool {
        device.uptime().saturating_sub(self.opened) > LONGEST_SESSION
    }

    // It needs much stack, and the commands do not run on top of it.
    #[inline(never)]
    fn check(
        &self,
        number: u16,
        key: u32,
        name: &str,
        line: Option<&str>,
        signature: &[u8; SIGNATURE_LEN],
        device: &mut dyn Guard,
    ) -> Result<(), Refusal> {
        let mut buffer = [0; MAX_TO_SIGN];
        let message = ToSign {
            key,
            address: &self.address,
            random: &self.random,
            session: self.number,
            number,
            name,
            line,
        };
        let is_signed = message
            .write(&mut buffer)
            .is_some_and(|message| device.is_signed(key, message, signature));
        is_signed.then_some(()).ok_or(Refusal::Signature)
    }
}
