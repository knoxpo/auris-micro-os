//! The proof of a phone that comes back: fixed values, and what an attacker, an accident or a bad random
//! generator could try. The phone side is in `app`.

mod app;
mod common;

use std::process::Command;

use app::{App, Kept, Sure};
use auris_boot::Flash;
use auris_chip_esp32::layout;
use auris_pairing::*;
use auris_storage::Error;
use common::{
    sim::{PowerCut, Rng, Sim},
    *,
};

const HELLO: &[u8] = &[0, 1, 1, 0, 1, 0, 1, 1, 0, 2];
const WELCOME: &[u8] = &[0, 0x81, 1, 0, 1, 0, 1, 1, 0, 2, 2];
const DEVICE: [u8; 16] = [0xD1; 16];

fn known_phones() -> KnownPhones {
    KnownPhones::new(DeviceId::from_random(DEVICE).unwrap())
}

/// What `common::proof` stores for this phone.
fn kept(n: u8) -> Kept {
    let Proof { id, key, .. } = proof(n);
    Kept {
        device: DEVICE,
        id: id.0,
        key,
    }
}

/// A device with an owner, 1, and users.
fn device_with(phones: u8) -> Device {
    let mut d = Device::new(&layout::LITE_1M);
    for n in 1..=phones {
        d.pair(n).unwrap();
    }
    d.flash.operations = 0;
    d
}

/// The device side of one connection.
struct Link {
    known: KnownPhones,
    proof: KnownProof,
    rng: Rng,
}

impl Link {
    fn new(seed: u64) -> Self {
        Self {
            known: known_phones(),
            proof: KnownProof::new(HELLO, WELCOME),
            rng: Rng(seed),
        }
    }
    fn begin(&mut self, d: &mut Device, prove: &[u8]) -> Result<Vec<u8>, Refusal> {
        let fill = |to: &mut [u8]| {
            to.copy_from_slice(&self.rng.bytes(to.len()));
            true
        };
        let known = &mut self.known;
        self.proof
            .begin(known, &d.storage, &mut d.flash, prove, fill, d.now)
            .map(Vec::from)
    }
    fn finish(&mut self, d: &mut Device, prove: &[u8]) -> Result<&Proved, Refusal> {
        self.proof.finish(&d.storage, &mut d.flash, prove, d.now)
    }
}

fn number(seed: u64) -> [u8; 32] {
    Rng(seed).bytes(32).try_into().unwrap()
}

fn app(n: u8, seed: u64) -> App {
    App::new(&kept(n), HELLO, WELCOME, number(seed))
}

/// A whole proof. The device and the app have to agree on everything.
fn comes_back(d: &mut Device, n: u8, seed: u64) -> Sure {
    let app = app(n, seed);
    let mut link = Link::new(seed + 1);
    let answer = link.begin(d, &app.first_prove()).unwrap();
    let sure = app.second_prove(&answer).unwrap();
    let proved = link.finish(d, &sure.second_prove).unwrap();
    assert_eq!((proved.id(), proved.role() as u8), (id(n), sure.role));
    let keys = proved.keys();
    assert_eq!((keys.to_app, keys.to_device), (sure.to_app, sure.to_device));
    sure
}

#[test]
fn a_known_phone_gets_its_role_and_new_keys_each_time() {
    for mut d in devices() {
        d.pair(1).unwrap();
        d.pair(2).unwrap();
        d.flash.operations = 0;
        let mut keys = Vec::new();
        for seed in [10, 20] {
            for (n, role) in [(1, 2), (2, 1)] {
                let sure = comes_back(&mut d, n, seed);
                assert_eq!(sure.role, role);
                keys.extend([sure.to_app, sure.to_device]);
            }
        }
        for (at, key) in keys.iter().enumerate() {
            assert!(!keys[..at].contains(key));
        }
        assert_eq!(d.flash.operations, 0);
        d.restart();
        comes_back(&mut d, 1, 30);
    }
}

/// A case of `known_phone.py`.
struct Case(Vec<(String, Vec<u8>)>);

impl Case {
    fn all(text: &str) -> Vec<Self> {
        let bytes = |hex: &str| {
            let two = |n| u8::from_str_radix(&hex[n..n + 2], 16).unwrap();
            (0..hex.len()).step_by(2).map(two).collect()
        };
        let line = |line: &str| {
            let (name, hex) = line.split_once(' ').unwrap();
            (name.to_string(), bytes(hex))
        };
        let cases = text.split("\n\n");
        cases.map(|c| Self(c.lines().map(line).collect())).collect()
    }
    fn get(&self, name: &str) -> &[u8] {
        &self.0.iter().find(|(n, _)| n == name).unwrap().1
    }
    fn array<const N: usize>(&self, name: &str) -> [u8; N] {
        self.get(name).try_into().unwrap()
    }

    /// The device, and the app of these tests, give the values that Python gave.
    fn check(&self) {
        let mut d = Device::new(&layout::LITE_1M);
        let is_owner = self.get("role") == [2];
        if !is_owner {
            d.pair(9).unwrap();
        }
        d.pairing.button(d.now);
        let of = d.start(1).unwrap();
        let phone = Proof {
            id: PhoneId(self.array("phone")),
            key: self.array("key"),
            bond: [7; 40],
        };
        d.finish(of, Some(phone)).unwrap();

        let device = DeviceId::from_random(self.array("device")).unwrap();
        let mut known = KnownPhones::new(device);
        let mut proof = KnownProof::new(self.get("hello"), self.get("welcome"));
        let fill = |to: &mut [u8]| {
            to[..32].copy_from_slice(self.get("device_number"));
            to[32..].fill(3);
            true
        };
        let first = self.get("first_prove");
        let answer = proof.begin(&mut known, &d.storage, &mut d.flash, first, fill, d.now);
        assert_eq!(answer.unwrap(), self.get("continue"));
        let second = self.get("second_prove");
        let proved = proof.finish(&d.storage, &mut d.flash, second, d.now);
        let proved = proved.unwrap();
        assert_eq!([proved.role() as u8], self.get("role"));
        assert_eq!(proved.keys().to_app, self.get("to_app"));
        assert_eq!(proved.keys().to_device, self.get("to_device"));

        let kept = Kept {
            device: self.array("device"),
            id: self.array("phone"),
            key: self.array("key"),
        };
        let (hello, welcome) = (self.get("hello"), self.get("welcome"));
        let app = App::new(&kept, hello, welcome, self.array("app_number"));
        assert_eq!(app.first_prove(), first);
        let sure = Sure {
            second_prove: second.to_vec(),
            role: self.get("role")[0],
            to_app: self.array("to_app"),
            to_device: self.array("to_device"),
        };
        assert_eq!(app.second_prove(self.get("continue")), Some(sure));
    }
}

const FIXED: &str = include_str!("known_phone.txt");

#[test]
fn the_fixed_values_are_right() {
    let cases = Case::all(FIXED);
    assert_eq!(cases.len(), 3);
    cases.iter().for_each(Case::check);
}

#[test]
fn python_gives_the_fixed_values_and_agrees_in_200_random_cases() {
    let python = |arguments: &[&str]| {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/known_phone.py");
        let mut python = Command::new("/usr/bin/python3");
        let output = python.args(["-I", script]).args(arguments).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(python(&[]), FIXED);
    let cases = Case::all(&python(&["200"]));
    assert_eq!(cases.len(), 200);
    cases.iter().for_each(Case::check);
}

/// Runs a proof of phone 1 in which one message is changed on its way, or what a side believes. Says whether the
/// app was sure of the device, and whether the device let the phone in.
fn changed(d: &mut Device, change: &dyn Fn(&str, &mut Vec<u8>)) -> (bool, bool) {
    let with = |name: &str, value: &[u8]| {
        let mut value = value.to_vec();
        change(name, &mut value);
        value
    };
    let kept = kept(1);
    let app = App::new(&kept, HELLO, WELCOME, number(1));
    let device = with("device", &DEVICE).try_into().unwrap();
    let mut known = KnownPhones::new(DeviceId::from_random(device).unwrap());
    let mut proof = KnownProof::new(&with("hello", HELLO), &with("welcome", WELCOME));
    let fill = |to: &mut [u8]| {
        to.copy_from_slice(&Rng(2).bytes(64));
        true
    };
    let first = with("first", &app.first_prove());
    let answer = proof.begin(&mut known, &d.storage, &mut d.flash, &first, fill, d.now);
    let Ok(answer) = answer else {
        return (false, false);
    };
    let received = with("continue", &answer);
    let sure = app.second_prove(&received);
    // An app stops here if it is not sure. A bad one goes on, with the best that it can calculate.
    let is_sure = sure.is_some();
    let second = sure.map(|sure| sure.second_prove).unwrap_or_else(|| {
        let honest = app.second_prove(&answer);
        honest.map_or(vec![0x11; 33], |sure| sure.second_prove)
    });
    let second = with("second", &second);
    let finished = proof.finish(&d.storage, &mut d.flash, &second, d.now);
    let is_in = finished.map_err(|e| assert_eq!(e, Refusal::NotProved));
    (is_sure, is_in.is_ok())
}

#[test]
fn every_changed_bit_is_refused() {
    let mut d = device_with(1);
    assert_eq!(changed(&mut d, &|_, _| {}), (true, true));
    let mut bits = 0;
    for (name, length) in [
        ("hello", HELLO.len()),
        ("welcome", WELCOME.len()),
        ("device", 16),
        ("first", FIRST_PROVE),
        ("continue", CONTINUE),
        ("second", SECOND_PROVE),
    ] {
        for bit in 0..length * 8 {
            let change = |at: &str, value: &mut Vec<u8>| {
                if at == name {
                    value[bit / 8] ^= 1 << (bit % 8);
                }
            };
            let (is_sure, is_in) = changed(&mut d, &change);
            // Only the last message comes after the app was sure.
            assert_eq!(is_sure, name == "second", "{name} {bit}");
            // A changed answer stops the app. If it went on with the right proof, the device could not know.
            assert_eq!(is_in, name == "continue", "{name} {bit}");
            bits += 1;
        }
        // Cut, and one byte longer.
        for length in (0..length).chain([length + 1]) {
            let change = |at: &str, value: &mut Vec<u8>| {
                if at == name {
                    value.resize(length, 0);
                }
            };
            if name != "device" {
                let (is_sure, is_in) = changed(&mut d, &change);
                assert!(!is_sure || name == "second", "{name} {length}");
                assert!(!is_in || name == "continue", "{name} {length}");
            }
        }
    }
    assert_eq!(bits, 8 * (10 + 11 + 16 + 49 + 65 + 33));
    // A byte that moves from Hello to Welcome.
    let moved = |at: &str, value: &mut Vec<u8>| match at {
        "hello" => drop(value.pop()),
        "welcome" => value.insert(0, *HELLO.last().unwrap()),
        _ => {}
    };
    assert_eq!(changed(&mut d, &moved), (false, false));
}

#[test]
fn a_recording_is_worth_nothing() {
    let mut d = device_with(1);
    let app = app(1, 1);
    let mut link = Link::new(2);
    let answer = link.begin(&mut d, &app.first_prove()).unwrap();
    let sure = app.second_prove(&answer).unwrap();
    link.finish(&mut d, &sure.second_prove).unwrap();

    // To the device, in the same connection and in a new one.
    let again = link.finish(&mut d, &sure.second_prove);
    assert_eq!(again.unwrap_err(), Refusal::NotProved);
    let mut next = Link::new(3);
    let other = next.begin(&mut d, &app.first_prove()).unwrap();
    assert_ne!(other, answer);
    let replayed = next.finish(&mut d, &sure.second_prove);
    assert_eq!(replayed.unwrap_err(), Refusal::NotProved);
    // To the app, whose number is a new one.
    assert_eq!(self::app(1, 4).second_prove(&answer), None);
}

#[test]
fn a_proof_that_goes_back_to_its_sender_is_refused() {
    let mut d = device_with(1);
    let app = app(1, 1);
    let mut link = Link::new(2);
    let answer = link.begin(&mut d, &app.first_prove()).unwrap();
    // The device gets its own HMAC as that of the app.
    let mirrored = [&[SECOND][..], &answer[33..]].concat();
    let refused = link.finish(&mut d, &mirrored);
    assert_eq!(refused.unwrap_err(), Refusal::NotProved);
    // The app gets its own number and proof as those of the device.
    let sure = app.second_prove(&answer).unwrap();
    let own = [&[FIRST][..], &app.first_prove()[17..], &answer[33..]].concat();
    assert_eq!(app.second_prove(&own), None);
    let own = [&answer[..33], &sure.second_prove[1..]].concat();
    assert_eq!(app.second_prove(&own), None);

    // Two connections, in which an attacker without the key asks the device for what he needs in the other one.
    let mut first = Link::new(5);
    let mut second = Link::new(6);
    let asked = first.begin(&mut d, &app.first_prove()).unwrap();
    let mut with_its_number = app.first_prove();
    with_its_number[17..].copy_from_slice(&asked[1..33]);
    let answered = second.begin(&mut d, &with_its_number).unwrap();
    let taken = [&[SECOND][..], &answered[33..]].concat();
    let refused = first.finish(&mut d, &taken);
    assert_eq!(refused.unwrap_err(), Refusal::NotProved);
}

#[test]
fn swapped_messages_and_keys_do_not_fit() {
    let mut d = device_with(1);
    let app = app(1, 1);
    let mut link = Link::new(2);
    let sure = comes_back(&mut d, 1, 1);
    assert_ne!(sure.to_app, sure.to_device);
    // The second message first.
    let early = link.begin(&mut d, &sure.second_prove);
    assert_eq!(early.unwrap_err(), Refusal::NotProved);
    let mut link = Link::new(2);
    let early = link.finish(&mut d, &sure.second_prove);
    assert_eq!(early.unwrap_err(), Refusal::NotProved);
    // The first message twice.
    let mut link = Link::new(2);
    let answer = link.begin(&mut d, &app.first_prove()).unwrap();
    let twice = link.finish(&mut d, &app.first_prove());
    assert_eq!(twice.unwrap_err(), Refusal::NotProved);
    // The answer of the device as a message of the app.
    let mut link = Link::new(2);
    let mirrored = link.begin(&mut d, &answer);
    assert_eq!(mirrored.unwrap_err(), Refusal::NotProved);
}

/// What a phone sees of the device, up to the end.
fn seen(d: &mut Device, kept: &Kept, second: Option<Vec<u8>>) -> (usize, Refusal) {
    let app = App::new(kept, HELLO, WELCOME, number(7));
    let mut link = Link::new(8);
    let answer = link.begin(d, &app.first_prove()).unwrap();
    assert_eq!(app.second_prove(&answer), None);
    let second = second.unwrap_or(vec![SECOND; SECOND_PROVE]);
    (answer.len(), link.finish(d, &second).unwrap_err())
}

#[test]
fn an_unknown_phone_and_a_wrong_key_look_the_same() {
    for phones in [0, 1, 4] {
        let mut d = device_with(phones);
        let refused = (CONTINUE, Refusal::NotProved);
        let unknown = kept(77);
        assert_eq!(seen(&mut d, &unknown, None), refused);
        let mut wrong = kept(1);
        wrong.key[31] ^= 1;
        assert_eq!(seen(&mut d, &wrong, None), refused);
        assert_eq!(d.phones().len(), phones.into());
    }
}

/// The device calculates with some key also for a phone that it does not know. Nobody may get in with one that he
/// can guess.
#[test]
fn an_unknown_phone_does_not_get_in_with_a_key_that_is_easy_to_guess() {
    let mut d = device_with(1);
    for key in [[0; 32], [0xFF; 32], [FIRST; 32]] {
        let easy = Kept { key, ..kept(77) };
        let app = App::new(&easy, HELLO, WELCOME, number(1));
        let mut link = Link::new(2);
        let answer = link.begin(&mut d, &app.first_prove()).unwrap();
        assert_eq!(app.second_prove(&answer), None);
        // With the right random number of the device, and everything else that the key gives.
        for role in [1, 2] {
            let second = forged(&easy, &answer[1..33], role);
            let mut link = Link::new(2);
            assert_eq!(link.begin(&mut d, &app.first_prove()).unwrap(), answer);
            let refused = link.finish(&mut d, &second);
            assert_eq!(refused.unwrap_err(), Refusal::NotProved);
        }
    }
}

/// The second message for a key and a random number of the device, without a device that has the key.
fn forged(kept: &Kept, device_number: &[u8], role: u8) -> Vec<u8> {
    let mut d = Device::new(&layout::LITE_1M);
    if role == 1 {
        d.pair(9).unwrap();
    }
    d.pairing.button(d.now);
    let of = d.start(1).unwrap();
    let phone = Proof {
        id: PhoneId(kept.id),
        key: kept.key,
        bond: [7; 40],
    };
    assert_eq!(d.finish(of, Some(phone)).unwrap() as u8, role);
    let app = App::new(kept, HELLO, WELCOME, number(1));
    let mut proof = KnownProof::new(HELLO, WELCOME);
    let fill = |to: &mut [u8]| {
        to.fill(1);
        to[..32].copy_from_slice(device_number);
        true
    };
    let (known, first) = (&mut known_phones(), app.first_prove());
    let answer = proof.begin(known, &d.storage, &mut d.flash, &first, fill, d.now);
    let sure = app.second_prove(&answer.unwrap()).unwrap();
    // It is right where the key is stored.
    proof
        .finish(&d.storage, &mut d.flash, &sure.second_prove, d.now)
        .unwrap();
    sure.second_prove
}

#[test]
fn a_phone_that_is_removed_does_not_come_back() {
    // Before its proof, and in the middle of it.
    let mut d = device_with(3);
    let app = app(2, 1);
    let mut link = Link::new(2);
    let answer = link.begin(&mut d, &app.first_prove()).unwrap();
    let sure = app.second_prove(&answer).unwrap();
    d.forget_others(&id(1)).unwrap();
    let refused = link.finish(&mut d, &sure.second_prove);
    assert_eq!(refused.unwrap_err(), Refusal::NotProved);
    let refused = (CONTINUE, Refusal::NotProved);
    assert_eq!(seen(&mut d, &kept(2), None), refused);
    comes_back(&mut d, 1, 5);
    // The app of the owner was installed again, in the middle of a proof of the old one.
    let app = self::app(1, 1);
    let mut link = Link::new(2);
    let answer = link.begin(&mut d, &app.first_prove()).unwrap();
    let sure = app.second_prove(&answer).unwrap();
    d.pairing.button(d.now);
    let of = d.start_as(1, Some(id(1))).unwrap();
    d.finish(of, Some(proof(6))).unwrap();
    let old = link.finish(&mut d, &sure.second_prove);
    assert_eq!(old.unwrap_err(), Refusal::NotProved);
    comes_back(&mut d, 6, 9);
}

/// The list changes in the middle of a proof, and the phone knows what the device calculates with now.
#[test]
fn a_proof_ends_if_the_place_of_the_phone_changes_meanwhile() {
    let begin = |d: &mut Device, n: u8| {
        let mut link = Link::new(2);
        let answer = link.begin(d, &app(n, 1).first_prove()).unwrap();
        (link, answer)
    };
    let refused = |mut link: Link, d: &mut Device, second: &[u8]| {
        assert_eq!(link.finish(d, second).unwrap_err(), Refusal::NotProved);
    };
    // Removed. The device then calculates with zeros, so that it takes as long as before.
    let mut d = device_with(2);
    let (link, answer) = begin(&mut d, 2);
    d.forget_others(&id(1)).unwrap();
    let zeros = Kept {
        key: [0; 32],
        ..kept(2)
    };
    refused(link, &mut d, &forged(&zeros, &answer[1..33], 1));
    // Not known before, and paired since then in another connection.
    let (link, answer) = begin(&mut d, 3);
    let now = d.now;
    d.pair(3).unwrap();
    d.now = now;
    refused(link, &mut d, &forged(&kept(3), &answer[1..33], 1));
    // A user, and since then the owner. It may come back with a new proof.
    let (link, answer) = begin(&mut d, 3);
    d.reset().unwrap();
    d.pair(3).unwrap();
    d.now = now;
    for role in [1, 2] {
        let second = forged(&kept(3), &answer[1..33], role);
        let (mut new, _) = begin(&mut d, 3);
        assert_eq!(new.finish(&mut d, &second).is_ok(), role == 2);
    }
    refused(link, &mut d, &forged(&kept(3), &answer[1..33], 1));
}

#[test]
fn after_a_factory_reset_nobody_is_known() {
    for mut d in devices() {
        d.pair(1).unwrap();
        let app = app(1, 1);
        let mut link = Link::new(2);
        let answer = link.begin(&mut d, &app.first_prove()).unwrap();
        let sure = app.second_prove(&answer).unwrap();
        d.reset().unwrap();
        let refused = link.finish(&mut d, &sure.second_prove);
        assert_eq!(refused.unwrap_err(), Refusal::NotProved);
        d.restart();
        let refused = (CONTINUE, Refusal::NotProved);
        assert_eq!(seen(&mut d, &kept(1), None), refused);
        // The same ID with a new key, and a new owner.
        d.pair(3).unwrap();
        assert_eq!(seen(&mut d, &kept(1), None), refused);
        comes_back(&mut d, 3, 4);
    }
}

/// The reset breaks off after its mark and before the phones are erased, and the device goes on.
#[test]
fn while_a_reset_is_not_finished_every_phone_is_refused_alike() {
    let mut in_time = 0;
    for works in 0..20 {
        let mut d = device_with(1);
        let app1 = app(1, 1);
        let mut link = Link::new(2);
        let answer = link.begin(&mut d, &app1.first_prove()).unwrap();
        let sure = app1.second_prove(&answer).unwrap();
        d.flash.fail_once = Some(works);
        d.flash.fail_more = usize::MAX;
        assert_eq!(d.reset(), Err(Error::Flash(PowerCut)));
        d.flash.fail_once = None;
        let all = phones(&d.storage, &mut d.flash).unwrap();
        let is_there = all.iter().flatten().any(|phone| phone.id == id(1));
        d.pairing.button(d.now);
        let has_mark = d.check() == Err(Refusal::Failed);
        if !(is_there && has_mark) {
            continue;
        }
        in_time += 1;
        for n in [1, 77] {
            let first = app(n, 1).first_prove();
            let refused = Link::new(3).begin(&mut d, &first);
            assert_eq!(refused.unwrap_err(), Refusal::Failed);
        }
        let refused = link.finish(&mut d, &sure.second_prove);
        assert_eq!(refused.unwrap_err(), Refusal::Failed);
    }
    assert!(in_time > 0);
}

#[test]
fn two_phones_at_once_do_not_disturb_each_other() {
    let mut d = device_with(2);
    // Both connections of a device have the same random generator and the same list.
    let mut known = known_phones();
    let mut rng = Rng(1);
    let mut fill = |to: &mut [u8]| {
        to.copy_from_slice(&rng.bytes(to.len()));
        true
    };
    // Two phones, and then one phone twice, for example while its old connection has not ended yet.
    for (a, b) in [(1, 2), (1, 1)] {
        let apps = [app(a, 1), app(b, 2)];
        let mut proofs = [0, 1].map(|_| KnownProof::new(HELLO, WELCOME));
        let sure = [0, 1].map(|n| {
            let first = apps[n].first_prove();
            let (storage, flash) = (&d.storage, &mut d.flash);
            let answer = proofs[n].begin(&mut known, storage, flash, &first, &mut fill, d.now);
            apps[n].second_prove(&answer.unwrap()).unwrap()
        });
        assert_ne!(sure[0].to_app, sure[1].to_app);
        // The second one ends first.
        for n in [1, 0] {
            let second = &sure[n].second_prove;
            let proved = proofs[n].finish(&d.storage, &mut d.flash, second, d.now);
            assert_eq!(proved.unwrap().keys().to_app, sure[n].to_app);
        }
        // And each with the proof of the other.
        let mut proofs = [0, 1].map(|_| KnownProof::new(HELLO, WELCOME));
        let sure = [0, 1].map(|n| {
            let first = apps[n].first_prove();
            let (storage, flash) = (&d.storage, &mut d.flash);
            let answer = proofs[n].begin(&mut known, storage, flash, &first, &mut fill, d.now);
            apps[n].second_prove(&answer.unwrap()).unwrap()
        });
        for n in [0, 1] {
            let second = &sure[1 - n].second_prove;
            let proved = proofs[n].finish(&d.storage, &mut d.flash, second, d.now);
            assert_eq!(proved.unwrap_err(), Refusal::NotProved);
        }
    }
}

/// While a new phone is at its proof with the label code, the device does not send a known one away.
#[test]
fn a_known_phone_does_not_wait_for_a_new_one_and_a_wrong_key_blocks_nobody() {
    let mut d = device_with(1);
    d.pairing.button(d.now);
    let new = d.start(5).unwrap();
    let count = d.count();
    comes_back(&mut d, 1, 1);
    d.flash.operations = 0;
    for seed in 0..100 {
        let mut wrong = kept(1);
        wrong.key[0] ^= 1;
        let app = App::new(&wrong, HELLO, WELCOME, number(seed));
        let mut link = Link::new(seed);
        link.begin(&mut d, &app.first_prove()).unwrap();
        let refused = link.finish(&mut d, &[SECOND; SECOND_PROVE]);
        assert_eq!(refused.unwrap_err(), Refusal::NotProved);
    }
    // No try is counted, and flash does not wear.
    assert_eq!((d.count(), d.flash.operations), (count, 0));
    assert_eq!(d.finish(new, Some(proof(2))), Ok(Role::User));
}

/// Flash that counts what is read, and can fail once.
struct Counted<'a> {
    flash: &'a mut Sim,
    reads: usize,
    /// The number of the read that fails. All others work.
    fails: usize,
}

impl Flash for Counted<'_> {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        self.reads += 1;
        if self.reads == self.fails {
            return Err(PowerCut);
        }
        self.flash.read(offset, buf)
    }
    fn program(&mut self, _: u32, _: &[u8]) -> Result<(), PowerCut> {
        panic!("a proof writes nothing")
    }
    fn erase_sector(&mut self, _: u32) -> Result<(), PowerCut> {
        panic!("a proof erases nothing")
    }
}

#[test]
fn a_connection_gets_one_proof_and_then_the_device_does_not_work_for_it() {
    let mut d = device_with(1);
    let app = app(1, 1);
    let mut rng = Rng(2);
    // The start of each way to end the proof, and whether the device has begun.
    let short = vec![FIRST; 3];
    for (first, second) in [
        (app.first_prove(), Some(vec![SECOND; SECOND_PROVE])),
        (app.first_prove(), Some(app.first_prove())),
        (app.first_prove(), Some(vec![])),
        (short, None),
    ] {
        let mut known = known_phones();
        let mut proof = KnownProof::new(HELLO, WELCOME);
        let flash = &mut Counted {
            flash: &mut d.flash,
            reads: 0,
            fails: 0,
        };
        let fill = |to: &mut [u8]| {
            to.copy_from_slice(&rng.bytes(64));
            true
        };
        let answer = proof.begin(&mut known, &d.storage, flash, &first, fill, d.now);
        assert_eq!(answer.is_ok(), second.is_some());
        if let Some(second) = second {
            let refused = proof.finish(&d.storage, flash, &second, d.now);
            assert_eq!(refused.unwrap_err(), Refusal::NotProved);
        }
        flash.reads = 0;
        for _ in 0..3 {
            let fill = |_: &mut [u8]| panic!("no random numbers for this one");
            let first = &app.first_prove();
            let again = proof.begin(&mut known, &d.storage, flash, first, fill, d.now);
            assert_eq!(again.unwrap_err(), Refusal::NotProved);
            let again = proof.finish(&d.storage, flash, &[SECOND; SECOND_PROVE], d.now);
            assert_eq!(again.unwrap_err(), Refusal::NotProved);
        }
        assert_eq!(flash.reads, 0);
        assert!(proof.proved().is_none());
    }
}

/// The device reads as much for a phone that it knows as for one that it does not.
#[test]
fn the_reads_do_not_say_whether_a_phone_is_known() {
    let mut d = device_with(3);
    let mut reads = |n: u8| {
        let mut known = known_phones();
        let mut proof = KnownProof::new(HELLO, WELCOME);
        let flash = &mut Counted {
            flash: &mut d.flash,
            reads: 0,
            fails: 0,
        };
        let fill = |to: &mut [u8]| {
            to.copy_from_slice(&Rng(2).bytes(64));
            true
        };
        let first = app(n, 1).first_prove();
        let answer = proof.begin(&mut known, &d.storage, flash, &first, fill, d.now);
        answer.unwrap();
        let after_begin = flash.reads;
        let refused = proof.finish(&d.storage, flash, &[SECOND; SECOND_PROVE], d.now);
        refused.unwrap_err();
        (after_begin, flash.reads)
    };
    let unknown = reads(77);
    assert!(unknown.0 > 0 && unknown.1 > unknown.0);
    assert_eq!([1, 2, 3].map(reads), [unknown; 3]);
}

#[test]
fn flash_that_cannot_be_read_lets_nobody_in() {
    let mut d = device_with(1);
    let app = app(1, 1);
    let mut proof;
    let mut fails = 1;
    let mut failed = [0, 0];
    loop {
        let mut known = known_phones();
        proof = KnownProof::new(HELLO, WELCOME);
        let flash = &mut Counted {
            flash: &mut d.flash,
            reads: 0,
            fails,
        };
        let fill = |to: &mut [u8]| {
            to.copy_from_slice(&Rng(2).bytes(64));
            true
        };
        fails += 1;
        let first = &app.first_prove();
        let answer = match proof.begin(&mut known, &d.storage, flash, first, fill, d.now) {
            Ok(answer) => answer,
            Err(e) => {
                assert_eq!(e, Refusal::Failed);
                failed[0] += 1;
                continue;
            }
        };
        let second = app.second_prove(&answer).unwrap().second_prove;
        match proof.finish(&d.storage, flash, &second, d.now) {
            Ok(_) => break,
            Err(e) => assert_eq!(e, Refusal::Failed),
        }
        failed[1] += 1;
    }
    assert!(failed[0] > 0 && failed[1] > 0, "{failed:?}");
}

#[test]
fn a_proof_has_ten_seconds() {
    let mut d = device_with(1);
    for (after, is_in) in [(PROOF_MS - 1, true), (PROOF_MS, false)] {
        let app = app(1, 1);
        let mut link = Link::new(2);
        let answer = link.begin(&mut d, &app.first_prove()).unwrap();
        d.now += after;
        let sure = app.second_prove(&answer).unwrap();
        assert_eq!(link.finish(&mut d, &sure.second_prove).is_ok(), is_in);
    }
}

#[test]
fn without_good_random_numbers_there_is_no_answer() {
    type Fill<'a> = &'a dyn Fn(&mut [u8]) -> bool;
    let good = |seed: u64| {
        move |to: &mut [u8]| {
            to.copy_from_slice(&Rng(seed).bytes(64));
            true
        }
    };
    let bad: [(&str, Fill); 7] = [
        ("fails, and leaves zeros", &|_| false),
        ("fails, and leaves something", &|to| {
            to.copy_from_slice(&Rng(5).bytes(64));
            false
        }),
        ("leaves zeros, and says that it works", &|_| true),
        ("begins with zeros", &|to| {
            to[32..].copy_from_slice(&Rng(5).bytes(32));
            true
        }),
        ("stands still", &|to| {
            to.fill(0xFF);
            true
        }),
        ("gives the same 16 bytes again and again", &|to| {
            let same = Rng(5).bytes(16);
            to.chunks_mut(16).for_each(|c| c.copy_from_slice(&same));
            true
        }),
        ("stops in the middle", &|to| {
            to[..32].copy_from_slice(&Rng(5).bytes(32));
            true
        }),
    ];
    let mut d = device_with(1);
    let app = app(1, 1);
    // Also for a phone that is not known.
    for first in [app.first_prove(), self::app(77, 1).first_prove()] {
        let mut known = known_phones();
        let mut begin = |fill: Fill| {
            let mut proof = KnownProof::new(HELLO, WELCOME);
            let answer = proof.begin(&mut known, &d.storage, &mut d.flash, &first, fill, d.now);
            if answer.is_err() {
                let second = &[SECOND; SECOND_PROVE];
                let refused = proof.finish(&d.storage, &mut d.flash, second, d.now);
                assert_eq!(refused.unwrap_err(), Refusal::NotProved);
            }
            answer.map(drop)
        };
        for (what, fill) in bad {
            assert_eq!(begin(fill), Err(Refusal::Failed), "{what}");
        }
        assert_eq!(begin(&good(1)), Ok(()));
        for (what, fill) in bad {
            assert_eq!(begin(fill), Err(Refusal::Failed), "{what}, later");
        }
        // The same number twice, in another connection.
        assert_eq!(begin(&good(1)), Err(Refusal::Failed));
        assert_eq!(begin(&good(2)), Ok(()));
    }
}

/// This is the price of a generator that repeats after a restart, which the device does not notice: a recording
/// gives the role. It does not give the keys. So only sealing would stop it.
#[test]
fn a_generator_that_repeats_after_a_restart_lets_a_recording_in() {
    let mut d = device_with(1);
    let sure = comes_back(&mut d, 1, 1);
    d.restart();
    let mut link = Link::new(2);
    link.begin(&mut d, &app(1, 1).first_prove()).unwrap();
    assert!(link.finish(&mut d, &sure.second_prove).is_ok());
}

#[test]
fn a_phone_that_has_proved_itself_stays_so_and_shows_no_keys() {
    let mut d = device_with(1);
    let app = app(1, 1);
    let mut link = Link::new(2);
    assert!(link.proof.proved().is_none());
    let answer = link.begin(&mut d, &app.first_prove()).unwrap();
    assert!(link.proof.proved().is_none());
    let sure = app.second_prove(&answer).unwrap();
    link.finish(&mut d, &sure.second_prove).unwrap();
    let more = link.begin(&mut d, &app.first_prove());
    assert_eq!(more.unwrap_err(), Refusal::NotProved);
    let more = link.finish(&mut d, &sure.second_prove);
    assert_eq!(more.unwrap_err(), Refusal::NotProved);
    let proved = link.proof.proved().unwrap();
    assert_eq!(proved.keys().to_app, sure.to_app);
    assert_eq!(format!("{proved:?}"), "Proved(Owner)");
}
