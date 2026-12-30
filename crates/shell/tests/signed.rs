//! The shell of a release. Whatever comes over the cable, only what the owner of a key signed for this
//! session runs, and it runs once.

use std::{any::Any, fmt::Write};

use auris_crash::Record;
use auris_link::{Reader, Receiver, encode};
use auris_ota::{Boards, MAX_MANIFEST, Manifest};
use auris_shell::{
    App, Arguments, Command, Commands, Device, Groups, Guard, MAX_FRAME, MAX_LINE, MAX_TO_SIGN,
    NotChanged, Refusal, Reply, Request, SIGNED_BUFFER, SignedShell, State, Thread, ToSign,
};
use auris_signature::PublicKey;
use p256::ecdsa::{Signature, SigningKey, signature::Signer};

/// Keys that only exist in this test.
fn key(number: u8) -> SigningKey {
    SigningKey::from_slice(&[number; 32]).unwrap()
}

fn sign(key: &SigningKey, message: &[u8]) -> [u8; 64] {
    let signature: Signature = key.sign(message);
    signature.to_bytes().into()
}

const COMMANDS: &Commands = &Commands::new(&[&App::whole_program(&[Command::new(
    "level",
    "<percent>",
    "Sets the brightness",
    |cx, mut a: Arguments| {
        let percent = a.take::<u8>()?;
        let out = a.end()?;
        let levels = cx.downcast_ref::<Levels>().unwrap();
        levels.borrow_mut().push(percent);
        Some(writeln!(out, "brightness is {percent}").map_err(Into::into))
    },
)])]);

type Levels = std::cell::RefCell<Vec<u8>>;

struct Chip {
    address: [u8; 6],
    /// Counts up, so that each session gets others. None is a device without a noise source.
    random: Option<u8>,
    keys: Vec<(u32, [u8; 65])>,
    now: u64,
    checks: usize,
    rests: usize,
    restarts: usize,
    /// What `time` was called with.
    times: Vec<u64>,
}

impl Device for Chip {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        Some(([0, 3, 0], State::Confirmed))
    }

    fn uptime(&mut self) -> u64 {
        self.now
    }

    fn threads(&mut self, _: &mut dyn FnMut(usize, Thread)) {}

    fn crash(&mut self, _: u32) -> Option<Record> {
        None
    }

    fn set_priority(&mut self, _: u8, _: u8) -> Result<&'static str, NotChanged> {
        Ok("worker")
    }

    fn stop(&mut self) {}

    fn restart(&mut self) {
        self.restarts += 1;
    }

    fn set_time(&mut self, millis: u64, out: &mut dyn Write) -> auris_shell::Result {
        self.times.push(millis);
        if millis == 0 {
            return Err("not that one".into());
        }
        Ok(writeln!(out, "it is {millis}")?)
    }
}

impl Guard for Chip {
    fn random(&mut self) -> Option<[u8; 32]> {
        let number = self.random.as_mut()?;
        *number += 1;
        Some([*number; 32])
    }

    fn address(&mut self) -> [u8; 6] {
        self.address
    }

    fn is_signed(&mut self, key: u32, message: &[u8], signature: &[u8; 64]) -> bool {
        self.checks += 1;
        let known = self.keys.iter().find(|(id, _)| *id == key);
        known
            .and_then(|(_, key)| PublicKey::from_bytes(key))
            .is_some_and(|key| key.signed(message, signature))
    }

    fn rest(&mut self) {
        self.rests += 1;
    }
}

struct Running {
    reader: Reader<SIGNED_BUFFER>,
    shell: SignedShell,
    chip: Chip,
    levels: Levels,
}

const NAME: &str = "lamp";
const ADDRESS: [u8; 6] = [2, 0, 0, 0, 0, 1];
/// The ID of the key in all tests.
const ID: u32 = 2;

fn device() -> Running {
    device_with(NAME, Groups::LOOK_AND_CONTROL)
}

fn device_with(name: &'static str, groups: Groups) -> Running {
    let public = |number| {
        let point = key(number).verifying_key().to_encoded_point(false);
        point.as_bytes().try_into().unwrap()
    };
    Running {
        reader: Reader::new(),
        shell: SignedShell::new(name, groups, COMMANDS),
        chip: Chip {
            address: ADDRESS,
            random: Some(0),
            keys: vec![(ID, public(7)), (3, public(8))],
            now: 0,
            checks: 0,
            rests: 0,
            restarts: 0,
            times: Vec::new(),
        },
        levels: Levels::default(),
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Answer {
    Locked([u8; 32]),
    SignedIn(u8),
    Named(String),
    Started,
    Output(String),
    Ended(Option<String>),
    Refused(Refusal),
}
use Answer::*;

impl Running {
    /// Returns what the device sends.
    fn send(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut sent = Vec::new();
        for &byte in bytes {
            if let Some(input) = self.reader.take(byte) {
                let cx: &dyn Any = &self.levels;
                self.shell.take(&input, cx, &mut self.chip, &mut |bytes| {
                    assert!((1..=MAX_FRAME).contains(&bytes.len()));
                    sent.extend(bytes);
                });
            }
        }
        sent
    }

    fn ask(&mut self, frame: &[u8]) -> Vec<Answer> {
        answers(&self.send(frame))
    }

    fn open(&mut self, session: u32) -> [u8; 32] {
        match &self.ask(&frame(1, Request::Open { session }))[..] {
            [Locked(random)] => *random,
            other => panic!("{other:?}"),
        }
    }

    /// Opens a session, and signs in. The numbers go on with 3.
    fn signed_in(&mut self, session: u32) -> [u8; 32] {
        let random = self.open(session);
        let request = sign_in(&to_sign(session, 2, &random, None), &key(7));
        assert_eq!(self.ask(&request), [SignedIn(9)]);
        random
    }

    /// The same, whatever commands there are.
    fn signed_in_again(&mut self, session: u32) {
        let random = self.open(session);
        let request = sign_in(&to_sign(session, 2, &random, None), &key(7));
        assert!(matches!(self.ask(&request)[..], [SignedIn(_)]));
    }

    /// How much was done.
    fn acts(&self) -> (usize, usize) {
        (self.levels.borrow().len(), self.chip.restarts)
    }
}

fn answers(bytes: &[u8]) -> Vec<Answer> {
    let mut receiver = Receiver::<200>::new();
    let mut found = Vec::new();
    for &byte in bytes {
        let Some(frame) = receiver.take(byte) else {
            continue;
        };
        found.push(match Reply::read(&frame).expect("a reply") {
            Reply::Locked {
                version,
                address,
                random,
                name,
                ..
            } => {
                assert_eq!((version, *address, name), ([0, 3, 0], ADDRESS, NAME));
                Locked(*random)
            }
            Reply::SignedIn { commands } => SignedIn(commands),
            Reply::Command { name, .. } => Named(name.into()),
            Reply::Started => Started,
            Reply::Output { text, .. } => Output(String::from_utf8(text.to_vec()).unwrap()),
            Reply::Ended { problem, .. } => Ended(problem.map(Into::into)),
            Reply::Refused(why) => Refused(why),
            other @ Reply::Opened { .. } => panic!("{other:?}"),
        });
    }
    found
}

fn frame(number: u16, request: Request) -> Vec<u8> {
    let mut buffer = [0; SIGNED_BUFFER];
    encode(&mut buffer, request.kind(), number, |to| request.write(to))
        .unwrap()
        .to_vec()
}

/// What the owner of the key signs for the device of these tests.
fn to_sign<'a>(
    session: u32,
    number: u16,
    random: &'a [u8; 32],
    line: Option<&'a str>,
) -> ToSign<'a> {
    ToSign {
        key: ID,
        address: &ADDRESS,
        random,
        session,
        number,
        name: NAME,
        line,
    }
}

fn signature(what: &ToSign, key: &SigningKey) -> [u8; 64] {
    sign(key, what.write(&mut [0; MAX_TO_SIGN]).unwrap())
}

fn sign_in(what: &ToSign, by: &SigningKey) -> Vec<u8> {
    let signature = &signature(what, by);
    let (session, key) = (what.session, what.key);
    frame(
        what.number,
        Request::SignIn {
            session,
            key,
            signature,
        },
    )
}

fn run(what: &ToSign, by: &SigningKey) -> Vec<u8> {
    let (session, line) = (what.session, what.line.unwrap());
    let signature = &signature(what, by);
    frame(
        what.number,
        Request::SignedRun {
            session,
            signature,
            line,
        },
    )
}

const LEVEL: Option<&str> = Some("level 40");

fn worked() -> [Answer; 3] {
    [Started, Output("brightness is 40\n".into()), Ended(None)]
}

#[test]
fn whoever_signs_in_can_run_commands() {
    let mut device = device();
    let random = device.open(9);
    // The first answer may have got lost.
    assert_eq!(device.open(9), random);

    let list = frame(2, Request::List { command: 0 });
    assert_eq!(device.ask(&list), [Refused(Refusal::NotSignedIn)]);
    let early = run(&to_sign(9, 3, &random, LEVEL), &key(7));
    assert_eq!(device.ask(&early), [Refused(Refusal::NotSignedIn)]);
    assert_eq!(device.chip.checks, 0);

    let good = sign_in(&to_sign(9, 4, &random, None), &key(7));
    assert_eq!(device.ask(&good), [SignedIn(9)]);
    // Once more, because the answer may have got lost. It needs no second check.
    assert_eq!(device.ask(&good), [SignedIn(9)]);
    assert_eq!(device.chip.checks, 1);
    assert_eq!(device.ask(&list), [Named("crashes".into())]);

    let level = run(&to_sign(9, 5, &random, LEVEL), &key(7));
    assert_eq!(device.ask(&level), worked());
    let restart = run(&to_sign(9, 6, &random, Some("restart")), &key(7));
    assert_eq!(device.ask(&restart).last(), Some(&Ended(None)));
    assert_eq!((device.acts(), device.chip.rests), ((1, 1), 0));

    // Mistakes are not answered before the signature was checked, and cost no rest.
    for (number, line, why) in [
        (7, "nothing", Refusal::Unknown),
        (8, "level", Refusal::Arguments),
        (9, "level 40 1", Refusal::Arguments),
    ] {
        let wrong = run(&to_sign(9, number, &random, Some(line)), &key(7));
        assert_eq!(device.ask(&wrong), [Refused(why)]);
        assert_eq!(device.ask(&wrong), [Refused(why)]);
    }
    assert_eq!((device.acts(), device.chip.checks), ((1, 1), 6));
}

/// Nobody can sign with a terminal, and nobody gets around it.
#[test]
fn there_is_no_prompt_and_nothing_runs_without_a_signature() {
    let mut device = device();
    for text in ["\r", "\r\rlevel 40\r", "help\r\n", "restart\n"] {
        assert_eq!(device.send(text.as_bytes()), b"");
    }
    let random = device.signed_in(9);
    assert_eq!(device.send(b"\r\rlevel 40\rrestart\r"), b"");
    let (session, line) = (9, "level 40");
    let unsigned = frame(3, Request::Run { session, line });
    assert_eq!(device.ask(&unsigned), [Refused(Refusal::NotSignedIn)]);
    assert_eq!(device.acts(), (0, 0));
    let good = run(&to_sign(9, 4, &random, LEVEL), &key(7));
    assert_eq!(device.ask(&good), worked());
}

/// Each bit of a frame, with a checksum that is right again.
#[test]
fn a_changed_signature_or_command_runs_nothing() {
    let changed = |good: &[u8], check: &mut dyn FnMut(&[u8])| {
        let mut receiver = Receiver::<200>::new();
        let mut whole = None;
        for &byte in good {
            if let Some(frame) = receiver.take(byte) {
                whole = Some((frame.kind, frame.number, frame.message.to_vec()));
            }
        }
        let (kind, number, message) = whole.unwrap();
        for bit in 0..(message.len() + 2) * 8 {
            let (mut number, mut message) = (number, message.clone());
            match bit.checked_sub(16) {
                None => number ^= 1 << bit,
                Some(bit) => message[bit / 8] ^= 1 << (bit % 8),
            }
            let mut buffer = [0; SIGNED_BUFFER];
            let frame = encode(&mut buffer, kind, number, |to| to.put(&message));
            check(frame.unwrap());
        }
    };

    let mut device = device();
    let random = device.open(9);
    let good = sign_in(&to_sign(9, 2, &random, None), &key(7));
    changed(&good, &mut |bad| {
        let answers = device.ask(bad);
        assert!(matches!(answers[..], [Refused(_)]), "{answers:?}");
    });
    assert_eq!(device.ask(&good), [SignedIn(9)]);

    let rests = device.chip.rests;
    assert!(rests > 64 * 8 - 1, "each wrong signature costs a rest");
    let good = run(&to_sign(9, 3, &random, LEVEL), &key(7));
    changed(&good, &mut |bad| {
        // A character that no line can have is no request at all.
        let answers = device.ask(bad);
        assert!(matches!(answers[..], [Refused(_)] | []), "{answers:?}");
    });
    assert!(device.chip.rests >= rests + 64 * 8);
    assert_eq!(device.acts(), (0, 0));
    // None of that has used up the number.
    assert_eq!(device.ask(&good), worked());
}

/// Everything that went over the cable, in a new session, after a restart, and on another device.
#[test]
fn a_recorded_session_runs_nothing_again() {
    let mut first = device();
    let random = first.signed_in(9);
    let recorded = [
        frame(1, Request::Open { session: 9 }),
        sign_in(&to_sign(9, 2, &random, None), &key(7)),
        run(&to_sign(9, 3, &random, LEVEL), &key(7)),
        run(&to_sign(9, 4, &random, Some("restart")), &key(7)),
    ];
    for frame in &recorded[2..] {
        first.ask(frame);
    }
    assert_eq!(first.acts(), (1, 1));

    // In the same session: nothing runs twice, in whatever order it comes.
    for frame in recorded.iter().chain(recorded.iter().rev()) {
        first.ask(frame);
    }
    assert_eq!(first.acts(), (1, 1));

    // In a new session of the same device, also with the number of the old one.
    first.open(10);
    for frame in &recorded {
        first.ask(frame);
    }
    first.signed_in(11);
    for frame in &recorded[1..] {
        first.ask(frame);
    }
    assert_eq!(first.acts(), (1, 1));

    // On another device, or on this one after a restart: it makes other random bytes.
    let mut second = device();
    second.chip.random = Some(100);
    for frame in &recorded {
        second.ask(frame);
    }
    assert_eq!(second.acts(), (0, 0));

    // Even if another device made the same random bytes, its address is another one.
    let mut twin = device();
    twin.chip.address = [2, 0, 0, 0, 0, 2];
    twin.shell.take_all(&recorded, &mut twin.chip, &twin.levels);
    assert_eq!((twin.acts(), twin.chip.rests), ((0, 0), 1));

    // And so is the name of another product.
    let mut other = device_with("heater", Groups::LOOK);
    other
        .shell
        .take_all(&recorded, &mut other.chip, &other.levels);
    assert_eq!((other.acts(), other.chip.rests), ((0, 0), 1));
}

trait TakeAll {
    fn take_all(&mut self, frames: &[Vec<u8>], chip: &mut Chip, levels: &Levels);
}
impl TakeAll for SignedShell {
    /// Without a look at the answers.
    fn take_all(&mut self, frames: &[Vec<u8>], chip: &mut Chip, levels: &Levels) {
        let mut reader = Reader::<SIGNED_BUFFER>::new();
        for byte in frames.concat() {
            if let Some(input) = reader.take(byte) {
                self.take(&input, levels, chip, &mut |_| ());
            }
        }
    }
}

#[test]
fn a_repeated_command_runs_once() {
    let mut device = device();
    let random = device.signed_in(9);
    let first = run(&to_sign(9, 3, &random, LEVEL), &key(7));
    let second = run(&to_sign(9, 60_000, &random, Some("level 50")), &key(7));
    assert_eq!(device.ask(&first), worked());
    assert_eq!(device.ask(&first), [Ended(None)]);
    device.ask(&second);
    assert_eq!(device.ask(&first), [Refused(Refusal::TooLate)]);
    // An open shell starts again after the highest number. Here that would let recorded commands run again.
    let highest = run(&to_sign(9, u16::MAX, &random, LEVEL), &key(7));
    assert_eq!(device.ask(&highest), worked());
    for number in [0, 1, 3, 30_000, 60_000] {
        let more = run(&to_sign(9, number, &random, LEVEL), &key(7));
        assert_eq!(device.ask(&more), [Refused(Refusal::TooLate)]);
    }
    assert_eq!(*device.levels.borrow(), [40, 50, 40]);
    // None of the repeated ones cost a check.
    assert_eq!(device.chip.checks, 4);
}

/// Right signatures, but of somebody else, or of something else.
#[test]
fn a_foreign_signature_runs_nothing() {
    let mut device = device();
    let random = device.open(9);
    let good = to_sign(9, 2, &random, None);
    let refused = [Refused(Refusal::Signature)];
    let other_random = [0xAB; 32];
    let other_address = [2, 0, 0, 0, 0, 2];
    let wrong = |what: ToSign, by: u8| signature(&what, &key(by));
    // A key that the device does not know, or knows by another ID.
    let mut signatures = vec![
        wrong(good, 9),
        wrong(good, 8),
        wrong(ToSign { key: 3, ..good }, 7),
    ];
    for what in [
        ToSign {
            address: &other_address,
            ..good
        },
        ToSign {
            random: &other_random,
            ..good
        },
        ToSign { session: 8, ..good },
        ToSign { number: 3, ..good },
        ToSign {
            name: "heater",
            ..good
        },
        // For a command, and not to sign in.
        ToSign {
            line: Some(""),
            ..good
        },
        ToSign {
            line: LEVEL,
            ..good
        },
    ] {
        signatures.push(wrong(what, 7));
    }
    let count = signatures.len();
    for (at, signature) in signatures.iter().enumerate() {
        let (session, key) = (9, ID);
        let request = Request::SignIn {
            session,
            key,
            signature,
        };
        assert_eq!(device.ask(&frame(2, request)), refused, "{at}");
    }
    assert_eq!(device.chip.rests, count);
    // An ID that the device does not know.
    let nobody = sign_in(&ToSign { key: 4, ..good }, &key(7));
    assert_eq!(device.ask(&nobody), refused);

    // Once somebody is signed in, another key can neither sign in nor run anything.
    assert_eq!(device.ask(&sign_in(&good, &key(7))), [SignedIn(9)]);
    let other = ToSign { key: 3, ..good };
    assert_eq!(device.ask(&sign_in(&other, &key(8))), refused);
    for (what, by) in [(other, 8), (good, 8), (good, 9)] {
        let what = ToSign {
            number: 3,
            line: LEVEL,
            ..what
        };
        assert_eq!(device.ask(&run(&what, &key(by))), refused);
    }
    // The signature of another line, and that of signing in.
    for signature in [
        signature(&to_sign(9, 3, &random, Some("level 41")), &key(7)),
        signature(&to_sign(9, 3, &random, None), &key(7)),
    ] {
        let request = Request::SignedRun {
            session: 9,
            signature: &signature,
            line: "level 40",
        };
        assert_eq!(device.ask(&frame(3, request)), refused);
    }
    assert_eq!(device.acts(), (0, 0));
}

/// Somebody has used one key for both, against all advice. Still, neither signature is good for the other.
#[test]
fn a_signature_for_an_update_runs_nothing() {
    let mut buffer = [0; MAX_MANIFEST];
    let manifest = Manifest {
        product: NAME,
        boards: Boards::new(&[1]).unwrap(),
        target: 1,
        size: 1000,
        sha256: [1; 32],
        version: [0, 3, 0],
        epoch: 0,
        oldest_bootloader: 0,
        settings: 1,
        flash_layout: 1,
        release: 0,
        build: "0011223344556677",
        key: ID,
    };
    let manifest = manifest.encode(&mut buffer).unwrap();
    let signature = &sign(&key(7), manifest);

    let mut device = device();
    let random = device.open(9);
    let (session, key_id) = (9, ID);
    let request = Request::SignIn {
        session,
        key: key_id,
        signature,
    };
    let refused = [Refused(Refusal::Signature)];
    assert_eq!(device.ask(&frame(2, request)), refused);
    device.ask(&sign_in(&to_sign(9, 2, &random, None), &key(7)));
    let request = Request::SignedRun {
        session,
        signature,
        line: "level 40",
    };
    assert_eq!(device.ask(&frame(3, request)), refused);
    assert_eq!(device.acts(), (0, 0));

    // The other way round: what a shell signs is never a manifest.
    let mut buffer = [0; MAX_TO_SIGN];
    let shell = to_sign(9, 3, &random, LEVEL).write(&mut buffer).unwrap();
    assert!(Manifest::decode(shell).is_none());
    assert_ne!(shell[0], manifest[0]);
}

#[test]
fn what_is_signed_has_one_meaning() {
    let mut buffer = [0; MAX_TO_SIGN];
    let random = [5; 32];
    let what = ToSign {
        key: 0x0403_0201,
        address: &[1, 2, 3, 4, 5, 6],
        random: &random,
        session: 0x0D0C_0B0A,
        number: 0x0F0E,
        name: "lamp",
        line: Some("level 40"),
    };
    let expected = [
        &b"Auris shell, v1\n\x02\x01\x02\x03\x04\x01\x02\x03\x04\x05\x06"[..],
        &random,
        b"\x0A\x0B\x0C\x0D\x0E\x0F\x04lamplevel 40",
    ];
    assert_eq!(what.write(&mut buffer), Some(&expected.concat()[..]));
    // The border between name and line is signed too.
    let other = ToSign {
        name: "lampl",
        line: Some("evel 40"),
        ..what
    };
    assert_ne!(other.write(&mut buffer), Some(&expected.concat()[..]));

    let long = "x".repeat(MAX_LINE);
    let name = "n".repeat(32);
    let longest = ToSign {
        name: &name,
        line: Some(&long),
        ..what
    };
    assert_eq!(longest.write(&mut buffer).unwrap().len(), MAX_TO_SIGN);
    let (longer, long_name) = (format!("{long}x"), format!("{name}n"));
    for (name, line) in [(&name, &longer), (&long_name, &long)] {
        let line = Some(&line[..]);
        let what = ToSign { name, line, ..what };
        assert_eq!(what.write(&mut buffer), None);
    }
}

#[test]
fn without_random_bytes_nobody_signs_in() {
    let mut device = device();
    let random = device.signed_in(9);
    device.chip.random = None;
    let open = frame(1, Request::Open { session: 10 });
    assert_eq!(device.ask(&open), [Refused(Refusal::NoRandom)]);
    // The old session is over too, and there is none with random bytes that somebody knows.
    let level = run(&to_sign(9, 3, &random, LEVEL), &key(7));
    assert_eq!(device.ask(&level), [Refused(Refusal::NoSession)]);
    let zeros = [0; 32];
    let guess = sign_in(&to_sign(10, 2, &zeros, None), &key(7));
    assert_eq!(device.ask(&guess), [Refused(Refusal::NoSession)]);
    assert_eq!((device.acts(), device.chip.checks), ((0, 0), 1));
}

const SECONDS: u64 = 1_000_000;

/// Nothing makes it longer, also no command.
#[test]
fn a_session_ends_a_minute_after_it_was_opened() {
    let mut device = device();
    let random = device.signed_in(9);
    let level = |number, random| run(&to_sign(9, number, random, LEVEL), &key(7));
    for number in 3..6 {
        device.chip.now += 20 * SECONDS;
        assert_eq!(device.ask(&level(number, &random)), worked());
    }
    assert_eq!(device.open(9), random);
    device.chip.now += 1;
    let no_session = [Refused(Refusal::NoSession)];
    assert_eq!(device.ask(&level(6, &random)), no_session);
    let list = frame(2, Request::List { command: 0 });
    assert_eq!(device.ask(&list), [Refused(Refusal::NotSignedIn)]);
    let again = sign_in(&to_sign(9, 2, &random, None), &key(7));
    assert_eq!(device.ask(&again), no_session);
    // The end of the last command is still there, for a computer that did not hear of it. That runs nothing.
    assert_eq!(device.ask(&level(5, &random)), [Ended(None)]);
    assert_eq!(device.acts().0, 3);
    // The same number of the session gets new random bytes then.
    assert_ne!(device.open(9), random);
    assert_eq!(
        device.ask(&level(7, &random)),
        [Refused(Refusal::NotSignedIn)]
    );
    // A session that nobody signs in to ends too.
    let random = device.open(10);
    device.chip.now += 60 * SECONDS + 1;
    let late = sign_in(&to_sign(10, 2, &random, None), &key(7));
    assert_eq!(device.ask(&late), no_session);
    assert_eq!(device.acts().0, 3);
}

/// Somebody has recorded a signed command that did not reach the device, and sends it later.
#[test]
fn a_command_that_got_lost_runs_in_its_session_only() {
    let lost = |random| run(&to_sign(9, 3, random, LEVEL), &key(7));
    // The owner has left, and `auris` has ended the session with a new one that nobody signs in to.
    let mut left = device();
    let random = left.signed_in(9);
    left.open(10);
    assert_eq!(left.ask(&lost(&random)), [Refused(Refusal::NoSession)]);
    assert_eq!(left.acts(), (0, 0));

    // Somebody has kept that away from the device too. Then the clock ends the session.
    let mut late = device();
    let random = late.signed_in(9);
    late.chip.now += 60 * SECONDS + 1;
    assert_eq!(late.ask(&lost(&random)), [Refused(Refusal::NoSession)]);
    assert_eq!(late.acts(), (0, 0));

    // Until then it runs. The proposal and the site say so.
    let mut soon = device();
    let random = soon.signed_in(9);
    soon.chip.now += 60 * SECONDS;
    assert_eq!(soon.ask(&lost(&random)), worked());
}

/// Each command that runs gives those behind it no more time.
#[test]
fn kept_commands_do_not_make_a_session_longer() {
    let mut device = device();
    let random = device.signed_in(9);
    let kept = |number| run(&to_sign(9, number, &random, LEVEL), &key(7));
    let kept: Vec<_> = (3..15).map(kept).collect();
    for command in &kept {
        device.chip.now += 11 * SECONDS;
        device.ask(command);
    }
    assert_eq!(device.acts().0, 5);
}

#[test]
fn a_group_that_was_not_chosen_is_not_there() {
    let mut device = device_with(NAME, Groups::LOOK);
    let random = device.open(9);
    let request = sign_in(&to_sign(9, 2, &random, None), &key(7));
    assert_eq!(device.ask(&request), [SignedIn(7)]);
    let mut names = Vec::new();
    for command in 0..7 {
        match &device.ask(&frame(3, Request::List { command }))[..] {
            [Named(name)] => names.push(name.clone()),
            other => panic!("{other:?}"),
        }
    }
    let expected = [
        "crashes", "help", "power", "threads", "uptime", "version", "level",
    ];
    assert_eq!(names, expected);
    for (number, line) in [(3, "restart"), (4, "priority 1 5")] {
        let request = run(&to_sign(9, number, &random, Some(line)), &key(7));
        assert_eq!(device.ask(&request), [Refused(Refusal::Unknown)]);
    }
    let request = run(&to_sign(9, 5, &random, Some("help")), &key(7));
    let help: String = device
        .ask(&request)
        .into_iter()
        .filter_map(|answer| match answer {
            Output(text) => Some(text),
            _ => None,
        })
        .collect();
    assert!(help.contains("uptime") && !help.contains("restart") && !help.contains("priority"));
}

/// Only a program with a clock has `time`, and there it needs a signature like everything else.
#[test]
fn the_time_is_set_once_by_the_owner_of_the_key() {
    for (groups, commands) in [(Groups::LOOK_AND_TIME, 8), (Groups::ALL, 10)] {
        let mut device = device_with(NAME, groups);
        let random = device.open(9);
        let line = "time 1798639200000";
        let early = run(&to_sign(9, 2, &random, Some(line)), &key(7));
        assert_eq!(device.ask(&early), [Refused(Refusal::NotSignedIn)]);
        let plain = Request::Run { session: 9, line };
        let not_signed = frame(2, plain);
        assert_eq!(device.ask(&not_signed), [Refused(Refusal::NotSignedIn)]);
        let request = sign_in(&to_sign(9, 2, &random, None), &key(7));
        assert_eq!(device.ask(&request), [SignedIn(commands)]);
        assert_eq!(device.ask(&not_signed), [Refused(Refusal::NotSignedIn)]);

        let foreign = run(&to_sign(9, 3, &random, Some(line)), &key(8));
        assert_eq!(device.ask(&foreign), [Refused(Refusal::Signature)]);
        let good = run(&to_sign(9, 3, &random, Some(line)), &key(7));
        let said = Output("it is 1798639200000\n".into());
        assert_eq!(device.ask(&good), [Started, said, Ended(None)]);
        // Once more, then behind another command, and then in another session.
        assert_eq!(device.ask(&good), [Ended(None)]);
        let zero = run(&to_sign(9, 4, &random, Some("time 0")), &key(7));
        let why = Ended(Some("not that one".into()));
        assert_eq!(device.ask(&zero), [Started, why]);
        assert_eq!(device.ask(&good), [Refused(Refusal::TooLate)]);
        // Each number of 64 bits gets to the clock, and nothing else.
        for (number, line) in [
            (5, "time"),
            (6, "time -1"),
            (7, "time 18446744073709551616"),
            (8, "time 1798639200000 1"),
            (9, "time now"),
        ] {
            let wrong = run(&to_sign(9, number, &random, Some(line)), &key(7));
            assert_eq!(device.ask(&wrong), [Refused(Refusal::Arguments)], "{line}");
        }
        let most = run(
            &to_sign(9, 10, &random, Some("time 18446744073709551615")),
            &key(7),
        );
        assert_eq!(device.ask(&most).last(), Some(&Ended(None)));
        device.chip.now = auris_shell::LONGEST_SESSION + 1;
        let late = run(&to_sign(9, 11, &random, Some(line)), &key(7));
        assert_eq!(device.ask(&late), [Refused(Refusal::NoSession)]);
        device.signed_in_again(9);
        assert_eq!(device.ask(&good), [Refused(Refusal::Signature)]);
        assert_eq!(device.chip.times, [1_798_639_200_000, 0, u64::MAX]);
    }
    for groups in [Groups::LOOK, Groups::LOOK_AND_CONTROL] {
        let mut device = device_with(NAME, groups);
        let random = device.open(9);
        device.ask(&sign_in(&to_sign(9, 2, &random, None), &key(7)));
        let request = run(&to_sign(9, 3, &random, Some("time 5")), &key(7));
        assert_eq!(device.ask(&request), [Refused(Refusal::Unknown)]);
        assert!(device.chip.times.is_empty());
    }
}

/// Loses, damages, doubles and cuts each frame of a session. Whoever asks again gets there, and no command runs
/// twice.
#[test]
fn a_bad_line_runs_nothing_twice() {
    for spoiled in 0..5 {
        for how in 0..4 {
            let mut device = device();
            let mut sent = 0;
            let mut ask = |device: &mut Running, frame: &[u8], good: &dyn Fn(&Answer) -> bool| {
                for _ in 0..3 {
                    let half = frame.len() / 2;
                    let mut bytes = match (sent == spoiled, how) {
                        (false, _) => frame.to_vec(),
                        (true, 0) => Vec::new(),
                        (true, 1) => frame.to_vec(),
                        (true, 2) => [frame, frame].concat(),
                        (true, _) => frame[..half].to_vec(),
                    };
                    if sent == spoiled && how == 1 {
                        bytes[half] ^= 0x20;
                    }
                    sent += 1;
                    let answers = device.ask(&bytes);
                    if let Some(answer) = answers.iter().find(|answer| good(answer)) {
                        return answer.clone();
                    }
                }
                panic!("no answer: {spoiled} {how}");
            };
            let open = frame(1, Request::Open { session: 9 });
            let Locked(random) = ask(&mut device, &open, &|a| matches!(a, Locked(_))) else {
                unreachable!();
            };
            let request = sign_in(&to_sign(9, 2, &random, None), &key(7));
            ask(&mut device, &request, &|a| matches!(a, SignedIn(_)));
            for (number, line) in [(3, "level 1"), (4, "level 2"), (5, "restart")] {
                let request = run(&to_sign(9, number, &random, Some(line)), &key(7));
                ask(&mut device, &request, &|a| *a == Ended(None));
            }
            assert_eq!(*device.levels.borrow(), [1, 2], "{spoiled} {how}");
            assert_eq!((device.chip.restarts, device.chip.rests), (1, 0));
        }
    }
}

/// As the tables in the source and in the proposal say it.
#[test]
fn messages_have_these_bytes() {
    let bytes = |request: Request| {
        let mut receiver = Receiver::<200>::new();
        let frame = frame(5, request);
        let whole = frame.iter().find_map(|&byte| {
            let frame = receiver.take(byte)?;
            assert_eq!(Request::read_signed(&frame), Some(request));
            // An open shell takes none of them.
            assert_eq!(Request::read(&frame), None);
            Some((frame.kind, frame.message.to_vec()))
        });
        whole.unwrap()
    };
    let signature = &[9; 64];
    let request = Request::SignIn {
        session: 0x0403_0201,
        key: 0x0807_0605,
        signature,
    };
    let expected = [&[1, 2, 3, 4, 5, 6, 7, 8][..], signature].concat();
    assert_eq!(bytes(request), (19, expected));
    let request = Request::SignedRun {
        session: 0x0403_0201,
        signature,
        line: "help",
    };
    let expected = [&[1, 2, 3, 4][..], signature, b"help"].concat();
    assert_eq!(bytes(request), (20, expected));

    let reply = Reply::Locked {
        session: 0x0403_0201,
        version: [1, 2, 3],
        state: State::OnTrial,
        address: &ADDRESS,
        random: &[5; 32],
        name: NAME,
    };
    let mut buffer = [0; 200];
    let sent = encode(&mut buffer, reply.kind(), 1, |to| reply.write(to)).unwrap();
    assert!(sent.len() <= MAX_FRAME - 32 + NAME.len());
    let mut receiver = Receiver::<200>::new();
    let read = sent.iter().find_map(|&byte| {
        let frame = receiver.take(byte)?;
        assert_eq!(Reply::read(&frame), Some(reply));
        Some((frame.kind, frame.message.to_vec()))
    });
    let expected = [
        &[1, 2, 3, 4, 1, 0, 2, 0, 3, 0, 1][..],
        &ADDRESS,
        &[5; 32],
        b"lamp",
    ];
    assert_eq!(read, Some((151, expected.concat())));
}

/// Every kind with every length, and bytes without any order.
#[test]
fn noise_runs_nothing() {
    let mut device = device();
    device.signed_in(9);
    for kind in 0..=255 {
        for length in 0..190 {
            let message: Vec<u8> = (0..length)
                .map(|at| match at {
                    0 => 9,
                    1..4 => 0,
                    _ => b'a',
                })
                .collect();
            let mut buffer = [0; 220];
            let bytes = encode(&mut buffer, kind, 3, |to| to.put(&message)).unwrap();
            device.send(bytes);
        }
    }
    let mut state = 1u32;
    let mut noise = Vec::new();
    for _ in 0..100_000 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        noise.push((state >> 24) as u8);
    }
    device.send(&noise);
    assert_eq!(device.acts(), (0, 0));
}
