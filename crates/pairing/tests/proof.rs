//! The proof of the label code as messages. The app is the package `spake2plus`, and `label_code.py` has calculated
//! the bytes. `src/spake/tests.rs` tests the calculation itself.

mod common;

use auris_chip_esp32::layout::LITE_512K;
use auris_pairing::*;
use common::{
    Device,
    app::{self, HELLO, Knows, WELCOME},
    bond,
    cases::{self, Case},
    phones,
    sim::{Damage, Sim},
};

/// The Bluetooth keys of the phone in this connection. Each has its own address.
fn result_bond(connection: u32) -> [u8; 40] {
    let mut bond = [7; 40];
    bond[2] = connection as u8;
    bond
}

fn open() -> Device {
    open_as(*app::DEVICE)
}

fn open_as(id: [u8; 16]) -> Device {
    let mut d = Device::with_id(&LITE_512K, id);
    d.now += LONGEST_WAIT_MS;
    d.pairing.button(d.now);
    d
}

/// The share comes, with everything of the caller's choice.
fn begin(
    d: &mut Device,
    record: &CodeRecord,
    connection: u32,
    [hello, welcome, proof]: [&[u8]; 3],
    fill: impl FnMut(&mut [u8]) -> bool,
) -> Result<(), Refusal> {
    let phone = Candidate {
        connection,
        known: None,
        taken: None,
        hello,
        welcome,
        proof,
    };
    d.pairing
        .start(&mut d.storage, &mut d.flash, record, &phone, fill, d.now)
}

/// The same with the messages and random numbers that all tests use.
fn begin_with(d: &mut Device, connection: u32, proof: &[u8]) {
    begin(
        d,
        &app::record(),
        connection,
        [&HELLO, &WELCOME, proof],
        app::fill,
    )
    .unwrap();
}

fn answer(d: &mut Device, connection: u32) -> [u8; CODE_ANSWER] {
    let (answer, now) = app::answer(&mut d.pairing, connection, d.now).unwrap();
    d.now = now;
    answer
}

fn finish(d: &mut Device, connection: u32, proof: &[u8]) -> Result<Paired, Refusal> {
    finish_with_keys(d, connection, proof).map(|(paired, _)| paired)
}

fn finish_with_keys(
    d: &mut Device,
    connection: u32,
    proof: &[u8],
) -> Result<(Paired, ConnectionKeys), Refusal> {
    // Those of another connection must not stay there after an error.
    let mut keys = OLD_KEYS.with(|old| old.take());
    let (storage, flash) = (&mut d.storage, &mut d.flash);
    let bond = &result_bond(connection);
    let paired = d
        .pairing
        .finish(storage, flash, connection, proof, bond, &mut keys, d.now);
    assert_eq!(paired.is_ok(), keys.is_some());
    Ok((paired?, keys.unwrap()))
}

thread_local! {
    static OLD_KEYS: std::cell::Cell<Option<ConnectionKeys>> = const { std::cell::Cell::new(None) };
}

/// Nobody has a role, and the tries are still counted.
fn nobody_is_in(d: &mut Device, tries: u8) {
    let phones = phones(&d.storage, &mut d.flash).unwrap();
    assert!(phones.iter().all(|phone| phone.is_none()));
    assert_eq!(d.count(), Some(tries));
}

#[test]
fn every_byte_is_that_of_the_second_version_in_python() {
    let fixed = include_str!("label_code.txt");
    // Python still prints the file.
    let now = cases::python(&[]);
    for (fixed, now) in cases::read(fixed).iter().zip(&now) {
        assert_eq!(fixed.get("continue_2"), now.get("continue_2"));
        assert_eq!(fixed.get("to_device"), now.get("to_device"));
    }
    let random = cases::python(&["auris", "200"]);
    assert_eq!((now.len(), random.len()), (2, 200));
    for case in now.iter().chain(&random) {
        one_case(case);
    }
}

fn one_case(case: &Case) {
    let mut d = open_as(case.array("device"));
    let bytes = case.array("record");
    let record = CodeRecord::new(&bytes).unwrap();
    assert_eq!(record.first_answer()[..], *case.get("continue_1"));
    let messages = ["hello", "welcome", "prove_2"].map(|name| case.get(name));
    let y = |to: &mut [u8]| {
        to.copy_from_slice(case.get("y"));
        true
    };
    begin(&mut d, &record, 1, messages, y).unwrap();
    assert_eq!(answer(&mut d, 1)[..], *case.get("continue_2"));
    let (paired, keys) = finish_with_keys(&mut d, 1, case.get("prove_3")).unwrap();
    assert_eq!(paired.role(), Role::Owner);
    assert_eq!(paired.id().0, case.array("phone_id"));
    assert_eq!(keys.to_app(), &case.array("to_app"));
    assert_eq!(keys.to_device(), &case.array("to_device"));
    OLD_KEYS.set(Some(keys));
    let again = finish_with_keys(&mut d, 1, case.get("prove_3"));
    assert_eq!(again.unwrap_err(), Refusal::NotProved);
    assert!(OLD_KEYS.take().is_none());
    // The bytes of the stored phone.
    let [Some(phone), None, None, None] = phones(&d.storage, &mut d.flash).unwrap() else {
        panic!("not one phone");
    };
    assert_eq!((phone.id, phone.role), (paired.id(), Role::Owner));
    assert_eq!(phone.key, case.array("phone_key"));
    assert_eq!(phone.bond, result_bond(1));
    assert_eq!(d.count(), Some(0));
}

/// Both sides agree only if both saw the same messages. The app finds out first, and stops.
#[test]
fn a_changed_hello_or_welcome_gives_no_proof() {
    let app = Knows::default();
    let share = app.share(1);
    let mut changed = Vec::new();
    for which in 0..2 {
        for bit in 0..8 * [HELLO.len(), WELCOME.len()][which] {
            let mut messages = [HELLO.clone(), WELCOME.clone()];
            messages[which][bit / 8] ^= 1 << (bit % 8);
            changed.push(messages);
        }
    }
    // The same bytes with the border in another place, the other way round, and one that is missing.
    let all = [HELLO.clone(), WELCOME.clone()].concat();
    changed.push([all[..9].to_vec(), all[9..].to_vec()]);
    changed.push([all[..11].to_vec(), all[11..].to_vec()]);
    changed.push([WELCOME.clone(), HELLO.clone()]);
    changed.push([vec![], WELCOME.clone()]);
    changed.push([HELLO.clone(), vec![]]);
    for [hello, welcome] in &changed {
        let mut d = open();
        begin(
            &mut d,
            &app::record(),
            1,
            [hello, welcome, &share],
            app::fill,
        )
        .unwrap();
        let answer = answer(&mut d, 1);
        assert!(app.confirm(1, &answer).is_none());
        // An app that goes on all the same has the confirmation of what it saw.
        let mut other = open();
        begin_with(&mut other, 1, &share);
        let seen = common::app::answer(&mut other.pairing, 1, other.now).unwrap();
        let confirm = app.confirm(1, &seen.0).unwrap().0;
        assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::NotProved);
        nobody_is_in(&mut d, 1);
    }
}

/// Somebody between the two changes the answer of the device, above all the ID in it. The app notices, so it stores nothing
/// and sends no last message.
#[test]
fn a_changed_answer_or_device_id_gives_no_proof() {
    let app = Knows::default();
    let mut d = open();
    begin_with(&mut d, 1, &app.share(1));
    let sent = answer(&mut d, 1);
    assert_eq!(sent.len(), 114);
    // With its header, the length and the smallest message that an app may ask for.
    assert!(4 + 2 + sent.len() <= 128);
    assert_eq!(app::device_in(&sent), *app::DEVICE);
    assert!(app.confirm(1, &sent).is_some());
    // One bit in each byte, and every bit of the ID.
    let bits = (0..98).map(|byte| 8 * byte + byte % 8);
    for bit in bits.chain(8 * 98..8 * 114) {
        let mut wrong = sent;
        wrong[bit / 8] ^= 1 << (bit % 8);
        assert!(app.confirm(1, &wrong).is_none(), "bit {bit}");
    }
    // Without the ID, as it was before there was one, with a part of it, and with more.
    for length in 0..sent.len() {
        assert!(app.confirm(1, &sent[..length]).is_none());
    }
    assert!(app.confirm(1, &[&sent[..], &[0]].concat()).is_none());
}

/// Two devices that differ only in their ID. Neither the answer of the one nor what an app makes of it is any good for the
/// other. So a stored phone means that both sides used the same ID.
#[test]
fn both_confirmations_cover_the_device_id() {
    let app = Knows::default();
    let share = app.share(1);
    let (mut one, mut other) = (open(), open_as([0xD1; 16]));
    begin_with(&mut one, 1, &share);
    begin_with(&mut other, 1, &share);
    let (from_one, from_other) = (answer(&mut one, 1), answer(&mut other, 1));
    assert_eq!(from_one[..66], from_other[..66]);
    assert_ne!(from_one[66..98], from_other[66..98]);
    let swapped = [&from_one[..98], &from_other[98..]].concat();
    assert!(app.confirm(1, &swapped).is_none());
    // An app that goes on all the same, with the ID that it got.
    let (confirm, shared) = app.confirm(1, &from_other).unwrap();
    assert_ne!(app.confirm(1, &from_one).unwrap().1, shared);
    assert_eq!(
        finish(&mut one, 1, &confirm).unwrap_err(),
        Refusal::NotProved
    );
    nobody_is_in(&mut one, 1);
    assert!(finish(&mut other, 1, &confirm).is_ok());
}

/// The cost and the salt are part of the proof, and so is each byte of the record.
#[test]
fn a_changed_record_gives_no_proof() {
    let good: [u8; CODE_RECORD] = {
        let case = &cases::read(include_str!("label_code.txt"))[0];
        case.array("record")
    };
    let app = Knows::default();
    let share = app.share(1);
    let mut taken = 0;
    for byte in 0..CODE_RECORD {
        let mut bytes = good;
        bytes[byte] ^= 1;
        let Some(record) = CodeRecord::new(&bytes) else {
            // The version, or a point that is not on the curve any more.
            assert!(byte == 0 || byte >= 52);
            continue;
        };
        taken += 1;
        let mut d = open();
        begin(&mut d, &record, 1, [&HELLO, &WELCOME, &share], app::fill).unwrap();
        assert!(app.confirm(1, &answer(&mut d, 1)).is_none());
    }
    // Cost, salt and w0.
    assert_eq!(taken, 3 + 16 + 32);
    let text = format!("{:?}", CodeRecord::new(&good).unwrap());
    assert_eq!(text, "CodeRecord(secret)");
}

/// Each share that can fail gives an answer of the same length, at the same time, in the same number of pieces,
/// and then the same error. A count is in flash for each.
#[test]
fn all_failures_look_the_same_from_outside() {
    let right = Knows::default().share(1);
    let wrong_code = Knows {
        w0: [1; 32].to_vec(),
        ..Knows::default()
    };
    let record = cases::read(include_str!("label_code.txt"))[0].array::<CODE_RECORD>("record");
    // `w0*M` is what a phone sends that guesses w0, and has no number of its own.
    let point = |n: usize| [&[CODE_SHARE], &record[52 + 65 * n..][..65]].concat();
    let mut off_curve = right.clone();
    off_curve[65] ^= 1;
    let shares: Vec<Vec<u8>> = vec![
        right.clone(),
        wrong_code.share(1),
        point(0),
        point(1),
        point(2),
        off_curve,
        vec![],
        vec![CODE_SHARE],
        vec![CODE_SHARE, 0],
        [&[CODE_SHARE][..], &[0; 65]].concat(),
        [&right[..], &[0]].concat(),
        right[..65].to_vec(),
        right[..34].to_vec(),
        // Another step in place of this one.
        [&[CODE_BEGIN], &right[1..]].concat(),
        [&[CODE_CONFIRM], &right[1..]].concat(),
        vec![0x10; 66],
    ];
    let mut answers = Vec::new();
    for share in &shares {
        let mut d = open();
        begin_with(&mut d, 1, share);
        assert_eq!(d.count(), Some(1));
        let start = d.now;
        for _ in 0..3 {
            assert_eq!(d.pairing.answer(1, start), Ok(Answer::Again));
        }
        let ms = ANSWER_MS as u32;
        assert_eq!(d.pairing.answer(1, start), Ok(Answer::Wait { ms }));
        let early = start + ANSWER_MS - 1;
        assert_eq!(d.pairing.answer(1, early), Ok(Answer::Wait { ms: 1 }));
        d.now = start + ANSWER_MS;
        let Ok(Answer::Send(answer)) = d.pairing.answer(1, d.now) else {
            panic!("no answer for {share:?}");
        };
        // Only one.
        assert_eq!(d.pairing.answer(1, d.now), Err(Refusal::NotProved));
        assert_eq!(
            finish(&mut d, 1, &[CODE_CONFIRM; 33]).unwrap_err(),
            Refusal::NotProved
        );
        nobody_is_in(&mut d, 1);
        assert_eq!(d.pairing.answer(1, d.now), Err(Refusal::NotProved));
        answers.push(answer);
    }
    for (n, answer) in answers.iter().enumerate() {
        // The share of the device does not depend on that of the phone, and the confirmation always does.
        assert_eq!(answer[..66], answers[0][..66]);
        // Who does not know the code gets the ID of the device too, and it says nothing about his guess.
        assert_eq!(answer[98..], *app::DEVICE);
        if n > 0 && shares[n] != right {
            assert!(Knows::default().confirm(1, answer).is_none(), "{n}");
        }
    }
}

/// How long the calculation takes shows only in steps of [`ANSWER_MS`].
#[test]
fn the_answer_leaves_after_a_fixed_time() {
    for (took, leaves) in [
        (0, 1),
        (1, 1),
        (499, 1),
        (500, 1),
        (501, 2),
        (999, 2),
        (1_001, 3),
    ] {
        let mut d = open();
        begin_with(&mut d, 1, &Knows::default().share(1));
        let start = d.now;
        for _ in 0..3 {
            assert_eq!(d.pairing.answer(1, start + took), Ok(Answer::Again));
        }
        let at = start + leaves * ANSWER_MS;
        let mut now = start + took;
        if let Answer::Wait { ms } = d.pairing.answer(1, now).unwrap() {
            now += u64::from(ms);
        }
        assert_eq!(now.max(at), at, "{took}");
        assert!(now == at || took == 0);
    }
}

/// The time is over while it calculates, or before the last message.
#[test]
fn after_10_seconds_a_right_proof_is_too_late() {
    let app = Knows::default();
    for pieces in 0..=4 {
        let mut d = open();
        begin_with(&mut d, 1, &app.share(1));
        let end = d.now + PROOF_MS;
        for _ in 0..pieces.min(3) {
            assert_eq!(d.pairing.answer(1, end - 1), Ok(Answer::Again));
        }
        if pieces < 4 {
            assert_eq!(d.pairing.answer(1, end), Err(Refusal::NotProved));
            continue;
        }
    }
    for (late, result) in [(1, true), (0, false)] {
        let mut d = open();
        begin_with(&mut d, 1, &app.share(1));
        let end = d.now + PROOF_MS;
        let confirm = app.confirm(1, &answer(&mut d, 1)).unwrap().0;
        d.now = end - late;
        assert_eq!(finish(&mut d, 1, &confirm).is_ok(), result);
    }
}

/// The phone falls silent, and the program only asks for the time. `pairing-test` looks for the secrets afterwards.
#[test]
fn the_time_alone_ends_a_proof() {
    let app = Knows::default();
    for pieces in 0..=4 {
        let mut d = open();
        assert_eq!(d.pairing.tick(d.now), None);
        begin_with(&mut d, 1, &app.share(1));
        let begin = d.now;
        assert_eq!(d.pairing.tick(begin), Some(PROOF_MS as u32));
        for _ in 0..pieces.min(3) {
            assert_eq!(d.pairing.answer(1, begin), Ok(Answer::Again));
        }
        let sent = (pieces == 4).then(|| answer(&mut d, 1));
        assert_eq!(d.pairing.tick(begin + PROOF_MS - 1), Some(1));
        assert_eq!(d.pairing.tick(begin + PROOF_MS), None);
        // With an earlier time again, to see that it has really ended and is not only too late.
        d.now = begin + ANSWER_MS;
        assert_eq!(d.pairing.tick(d.now), None);
        assert_eq!(d.pairing.answer(1, d.now), Err(Refusal::NotProved));
        if let Some(sent) = sent {
            let confirm = app.confirm(1, &sent).unwrap().0;
            assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::NotProved);
        }
        nobody_is_in(&mut d, 1);
        // The next phone may start.
        begin_with(&mut d, 2, &app.share(2));
    }
}

/// What a caller may rely on: which refusal comes at which step, and whether the try is counted.
#[test]
fn each_refusal_comes_at_the_step_that_the_documentation_names() {
    let app = Knows::default();
    let (good, bad) = (app.share(1), vec![CODE_SHARE; 66]);
    // A bad share, and too late. The answer comes as always.
    let mut d = open();
    begin_with(&mut d, 1, &bad);
    answer(&mut d, 1);
    let wrong = finish(&mut d, 1, &[CODE_CONFIRM; 33]);
    assert_eq!(wrong.unwrap_err(), Refusal::NotProved);
    nobody_is_in(&mut d, 1);
    let mut d = open();
    begin_with(&mut d, 1, &good);
    let late = d.pairing.answer(1, d.now + PROOF_MS);
    assert_eq!(late, Err(Refusal::NotProved));
    nobody_is_in(&mut d, 1);
    // Right, but flash does not write.
    let mut d = open();
    begin_with(&mut d, 1, &good);
    let confirm = app.confirm(1, &answer(&mut d, 1)).unwrap().0;
    d.flash.left = Some((0, Damage::Nothing));
    assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::Failed);
    let mut flash = d.flash.clone();
    flash.left = None;
    nobody_is_in(&mut d.with(flash), 1);
}

#[test]
fn the_right_proof_before_the_answer_does_not_count() {
    let app = Knows::default();
    let share = app.share(1);
    let mut d = open();
    begin_with(&mut d, 1, &share);
    let confirm = app.confirm(1, &answer(&mut d, 1)).unwrap().0;
    for pieces in 0..=3 {
        let mut d = open();
        begin_with(&mut d, 1, &share);
        for _ in 0..pieces {
            assert_eq!(d.pairing.answer(1, d.now), Ok(Answer::Again));
        }
        assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::NotProved);
        nobody_is_in(&mut d, 1);
    }
}

/// Everything that was sent once is worth nothing in the next run, because the device has another number then.
#[test]
fn a_replay_gives_no_proof() {
    let app = Knows::default();
    let share = app.share(1);
    let mut d = open();
    begin_with(&mut d, 1, &share);
    let first = answer(&mut d, 1);
    let confirm = app.confirm(1, &first).unwrap().0;
    // The whole run once more, in place of the last message, and again after it.
    let _ = finish(&mut d, 1, &confirm).unwrap();
    assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::NotProved);
    let mut d = open();
    let other = |to: &mut [u8]| {
        to.fill(0x43);
        true
    };
    begin(&mut d, &app::record(), 2, [&HELLO, &WELCOME, &share], other).unwrap();
    let second = answer(&mut d, 2);
    assert!(first[..66] != second[..66] && first[66..98] != second[66..98]);
    assert_eq!(finish(&mut d, 2, &confirm).unwrap_err(), Refusal::NotProved);
    // An old answer of the device does not convince the app either, which has another number then too.
    assert!(app.confirm(2, &first).is_none());
    nobody_is_in(&mut d, 1);
}

#[test]
fn swapped_and_changed_last_messages_give_no_proof() {
    let app = Knows::default();
    let share = app.share(1);
    let mut d = open();
    begin_with(&mut d, 1, &share);
    let sent = answer(&mut d, 1);
    let confirm = app.confirm(1, &sent).unwrap().0;
    let mut wrong: Vec<Vec<u8>> = (0..33 * 8)
        .step_by(5)
        .map(|bit| {
            let mut wrong = confirm.clone();
            wrong[bit / 8] ^= 1 << (bit % 8);
            wrong
        })
        .collect();
    // What the device itself has sent, and what the app has sent before.
    wrong.push([&[CODE_CONFIRM], &sent[66..98]].concat());
    wrong.push(sent.to_vec());
    wrong.push(share.clone());
    wrong.push(vec![]);
    wrong.push(vec![CODE_CONFIRM]);
    wrong.push(confirm[..32].to_vec());
    wrong.push([&confirm[..], &[0]].concat());
    for wrong in &wrong {
        let mut d = open();
        begin_with(&mut d, 1, &share);
        answer(&mut d, 1);
        assert_eq!(finish(&mut d, 1, wrong).unwrap_err(), Refusal::NotProved);
        // No second attempt, also not with the right one.
        assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::NotProved);
        nobody_is_in(&mut d, 1);
    }
}

/// A phone that knows the code cannot be used by one beside it.
#[test]
fn two_phones_at_once_do_not_mix() {
    let app = Knows::default();
    let mut d = open();
    begin_with(&mut d, 1, &app.share(1));
    let busy = Refusal::Busy {
        wait_ms: PROOF_MS as u32,
    };
    let second = app.share(2);
    let refused = begin(
        &mut d,
        &app::record(),
        2,
        [&HELLO, &WELCOME, &second],
        app::fill,
    );
    assert_eq!(refused.unwrap_err(), busy);
    assert_eq!(d.count(), Some(1));
    // The other one gets no answer, takes no piece of the calculation, and cannot end the run.
    assert_eq!(d.pairing.answer(2, d.now), Err(Refusal::NotProved));
    d.pairing.gone(2);
    for _ in 0..3 {
        assert_eq!(d.pairing.answer(1, d.now), Ok(Answer::Again));
    }
    let sent = answer(&mut d, 1);
    let confirm = app.confirm(1, &sent).unwrap().0;
    assert_eq!(finish(&mut d, 2, &confirm).unwrap_err(), Refusal::NotProved);
    assert!(finish(&mut d, 1, &confirm).is_ok());

    // The first is gone, and the second starts: nothing of the first counts for it.
    let mut d = open();
    begin_with(&mut d, 1, &app.share(1));
    let sent = answer(&mut d, 1);
    let confirm = app.confirm(1, &sent).unwrap().0;
    d.pairing.gone(1);
    begin_with(&mut d, 2, &second);
    let other = answer(&mut d, 2);
    assert_eq!(finish(&mut d, 1, &confirm).unwrap_err(), Refusal::NotProved);
    let right = app.confirm(2, &other).unwrap().0;
    assert_eq!(finish(&mut d, 2, &confirm).unwrap_err(), Refusal::NotProved);
    assert_eq!(finish(&mut d, 2, &right).unwrap_err(), Refusal::NotProved);
    nobody_is_in(&mut d, 2);
}

/// Without random numbers there is no proof, and it is no try, because nobody learned anything.
#[test]
fn a_random_generator_that_fails_gives_no_proof_and_no_try() {
    let share = Knows::default().share(1);
    for (value, says_it_worked) in [(0x42, false), (0, true), (255, true)] {
        let mut d = open();
        let writes = d.flash.clone();
        let fill = |to: &mut [u8]| {
            to.fill(value);
            says_it_worked
        };
        let refused = begin(&mut d, &app::record(), 1, [&HELLO, &WELCOME, &share], fill);
        assert_eq!(refused.unwrap_err(), Refusal::Failed);
        assert_eq!(d.count(), None);
        assert!(same_flash(&writes, &d.flash));
        assert_eq!(d.pairing.answer(1, d.now), Err(Refusal::NotProved));
        // It is not blocked by that.
        begin_with(&mut d, 1, &share);
    }
}

fn same_flash(a: &Sim, b: &Sim) -> bool {
    a.data == b.data
}

/// The power goes at every write of a whole pairing. Whatever a phone could learn before, the try is counted then.
#[test]
fn no_answer_goes_out_before_its_try_is_in_flash() {
    let app = Knows::default();
    let share = app.share(1);
    let mut answered = 0;
    let mut refused = 0;
    let damages = [
        Damage::Nothing,
        Damage::Half,
        Damage::Scrambled(1),
        Damage::Nearly(2),
        Damage::Barely(3),
        Damage::All,
    ];
    let mut ended = 0;
    for (writes, damage) in (0..40).flat_map(|n| damages.map(|damage| (n, damage))) {
        let mut d = open();
        let before = d.flash.operations;
        d.flash.left = Some((writes, damage));
        let phone = Candidate {
            connection: 1,
            known: None,
            taken: None,
            hello: &HELLO,
            welcome: &WELCOME,
            proof: &share,
        };
        let started = d.pairing.start(
            &mut d.storage,
            &mut d.flash,
            &app::record(),
            &phone,
            app::fill,
            d.now,
        );
        if started.is_err() {
            assert_eq!(d.pairing.answer(1, d.now), Err(Refusal::NotProved));
            refused += 1;
            continue;
        }
        // The power goes now at the latest, right after the answer.
        let sent = answer(&mut d, 1);
        let mut flash = d.flash.clone();
        flash.left = None;
        assert_eq!(d.with(flash).count(), Some(1));
        // And here at a write of the last step.
        let confirm = app.confirm(1, &sent).unwrap().0;
        let result = finish(&mut d, 1, &confirm);
        let mut flash = d.flash.clone();
        let is_cut = flash.operations - before > writes;
        flash.left = None;
        let mut after = d.with(flash);
        let stored = phones(&after.storage, &mut after.flash).unwrap();
        let owners = stored.iter().flatten().count();
        match result {
            Ok(paired) => {
                assert_eq!(stored[0].as_ref().unwrap().id, paired.id());
                answered += 1;
            }
            Err(e) => {
                assert_eq!(e, Refusal::Failed);
                assert!(owners == 0 || is_cut);
            }
        }
        if owners == 0 {
            assert_eq!(after.count(), Some(1));
        }
        ended += u8::from(!is_cut);
    }
    assert!(
        refused > 0 && answered > 0 && ended > 0,
        "{refused} {answered} {ended}"
    );
}

/// The Bluetooth keys and the name of the phone are not mixed up between two pairings of one device.
#[test]
fn a_second_phone_gets_keys_of_its_own() {
    let mut d = open();
    let app = Knows::default();
    let mut all = Vec::new();
    for number in 1..=2 {
        d.now += LONGEST_WAIT_MS;
        d.pairing.button(d.now);
        begin_with(&mut d, number.into(), &app.share(number));
        let sent = answer(&mut d, number.into());
        let (confirm, _) = app.confirm(number, &sent).unwrap();
        let (_, keys) = finish_with_keys(&mut d, number.into(), &confirm).unwrap();
        assert_eq!(format!("{keys:?}"), "ConnectionKeys(secret)");
        all.extend([*keys.to_app(), *keys.to_device()]);
    }
    for phone in phones(&d.storage, &mut d.flash)
        .unwrap()
        .into_iter()
        .flatten()
    {
        all.push(phone.key);
        assert_ne!(phone.bond, bond(1));
    }
    assert_eq!(all.len(), 6);
    for (n, key) in all.iter().enumerate() {
        assert!(!all[..n].contains(key));
    }
}
