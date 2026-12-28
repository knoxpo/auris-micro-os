//! Both proofs together: a phone proves the label code, and comes back later with the key that it got from that. The app
//! side of the label code is the package `spake2plus`, and the rest of the app is in `known_app`.

mod common;
mod known_app;

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use auris_chip_esp32::layout::{FlashLayout, LITE_512K};
use auris_pairing::*;
use common::{
    sim::{Damage, Rng},
    *,
};
use known_app::{App, Kept, all, prove};

const DEVICE: [u8; 16] = [0xD1; 16];
const NEW: [u8; 40] = [0x11; 40];

/// What the app of this phone keeps after the label code. Calculated by the app alone, from the answer of a device. All
/// devices here have the same random numbers, so it fits each of them.
fn kept(n: u8) -> Kept {
    static KEPT: LazyLock<Mutex<HashMap<u8, Kept>>> = LazyLock::new(Mutex::default);
    let mut all = KEPT.lock().unwrap();
    let new = || {
        let mut d = Device::new(&LITE_512K);
        d.pairing.button(d.now);
        d.start(1, n).unwrap();
        let (answer, _) = app::answer(&mut d.pairing, 1, d.now).unwrap();
        let (_, shared) = app::Knows::default().confirm(n, &answer).unwrap();
        Kept::from_label(&shared, DEVICE)
    };
    all.entry(n).or_insert_with(new).clone()
}

/// The role of this phone if it comes back now, in a new connection.
fn comes_back(d: &mut Device, n: u8) -> Option<Role> {
    let proof = prove(d, &kept(n), n.into())?;
    proof.proved().map(Proved::role)
}

/// Its app was installed again, and has the number `new` now.
fn again(d: &mut Device, old: u8, new: u8) -> Result<Role, Refusal> {
    d.now += LONGEST_WAIT_MS;
    d.pairing.button(d.now);
    d.start_as(1, Some(PhoneId(kept(old).id)), new)?;
    d.finish(1, new)
}

#[test]
fn a_phone_comes_back_with_the_key_from_its_label_code() {
    for mut d in devices() {
        assert_eq!(comes_back(&mut d, 1), None);
        assert_eq!(d.pair(1), Ok(Role::Owner));
        assert_eq!(d.pair(2), Ok(Role::User));
        for _ in 0..3 {
            d.flash.operations = 0;
            assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
            assert_eq!(comes_back(&mut d, 2), Some(Role::User));
            assert_eq!(comes_back(&mut d, 3), None);
            // No button, no try and nothing written.
            assert_eq!((d.flash.operations, d.count()), (0, Some(0)));
            assert!(!d.pairing.is_open(d.now));
            d.restart();
        }
        // A wait after wrong codes is only for new phones.
        for _ in 0..WRONG_IN_A_ROW {
            d.now += LONGEST_WAIT_MS;
            d.pairing.button(d.now);
            d.start(9, 9).unwrap();
            d.fail(9);
        }
        assert!(matches!(d.check(), Err(Refusal::Blocked { .. })));
        assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));

        // The new app of a user has the place, and the key of the old one is worth nothing.
        assert_eq!(again(&mut d, 2, 4), Ok(Role::User));
        assert_eq!(comes_back(&mut d, 2), None);
        assert_eq!(comes_back(&mut d, 4), Some(Role::User));
        // That of the owner gets nothing, and the old key stays good.
        assert_eq!(again(&mut d, 1, 5), Err(Refusal::OwnersPlace));
        assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
        d.forget_others(&PhoneId(kept(1).id)).unwrap();
        assert_eq!(comes_back(&mut d, 4), None);
        d.reset().unwrap();
        assert_eq!(comes_back(&mut d, 1), None);
        assert_eq!(d.pair(2), Ok(Role::Owner));
        assert_eq!(comes_back(&mut d, 2), Some(Role::Owner));
    }
}

/// As `again`, but with these Bluetooth keys, and with everything that the program gets.
fn pair_as(d: &mut Device, known: Option<u8>, n: u8, bond: &[u8; 40]) -> Result<Paired, Refusal> {
    d.now += LONGEST_WAIT_MS;
    d.pairing.button(d.now);
    d.start_as(9, known.map(|n| PhoneId(kept(n).id)), n)?;
    let place = (&mut d.storage, &mut d.flash);
    app::finish(&mut d.pairing, place, 9, n, bond, d.now)
}

/// The old phone is still connected while a new one takes its place. Its `Proved` cannot notice that, so the program has
/// to hear whose connection it must end.
#[test]
fn the_program_hears_which_phone_was_replaced() {
    for mut d in devices() {
        for (n, role) in [(1, Role::Owner), (2, Role::User)] {
            let paired = pair_as(&mut d, None, n, &bond(n)).unwrap();
            assert_eq!((paired.role(), paired.replaced()), (role, None));
        }
        // The place of the owner is never taken, also not while he is connected.
        let owner = prove(&mut d, &kept(1), 1).unwrap();
        let refused = pair_as(&mut d, Some(1), 3, &bond(1)).unwrap_err();
        assert_eq!(refused, Refusal::OwnersPlace);
        let stored = owner.proved().unwrap();
        let stored = stored.replace_bond(&mut d.storage, &mut d.flash, None, &bond(1));
        assert_eq!(stored, Ok(()));
        for (old, new) in [(2, 3), (3, 4)] {
            let mut proof = prove(&mut d, &kept(old), 1).unwrap();
            let paired = pair_as(&mut d, Some(old), new, &bond(2)).unwrap();
            assert_eq!(paired.role(), Role::User);
            assert_eq!(paired.replaced(), Some(PhoneId(kept(old).id)));
            // That is why. It can change nothing in flash, but the role is still there.
            let proved = proof.proved().unwrap();
            assert_eq!(proved.role(), Role::User);
            let refused = proved.replace_bond(&mut d.storage, &mut d.flash, None, &NEW);
            assert_eq!(refused, Err(Refusal::NotProved));
            proof.end();
            assert!(proof.proved().is_none());
            let second = [SECOND; SECOND_PROVE];
            let refused = proof.finish(&d.storage, &mut d.flash, &second, d.now);
            assert_eq!(refused.unwrap_err(), Refusal::NotProved);
            assert_eq!(comes_back(&mut d, old), None);
            assert_eq!(comes_back(&mut d, new), Some(Role::User));
        }
        // One that was removed during the proof is not replaced: the new phone gets a free place.
        d.now += LONGEST_WAIT_MS;
        d.pairing.button(d.now);
        d.forget_others(&PhoneId(kept(1).id)).unwrap();
        let paired = pair_as(&mut d, Some(4), 2, &bond(2)).unwrap();
        assert_eq!((paired.role(), paired.replaced()), (Role::User, None));
    }
}

/// Otherwise the phone that has the address could never get new Bluetooth keys for it.
#[test]
fn a_new_phone_cannot_have_the_address_of_another_one() {
    for mut d in devices() {
        assert_eq!(d.pair(1), Ok(Role::Owner));
        assert_eq!(d.pair(2), Ok(Role::User));
        // The kind of address and the address are the same, and all the rest is not.
        let with_address_of = |n: u8| {
            let mut keys = NEW;
            keys[1..8].copy_from_slice(&bond(n)[1..8]);
            keys
        };
        assert_eq!(d.pair(4), Ok(Role::User));
        let before = all(&mut d);
        // As a new phone, and as a known one with the address of another. The app hears whether that is the owner.
        for (known, address, why) in [
            (None, 1, Refusal::OwnersPlace),
            (None, 2, Refusal::NotAllowed),
            (Some(4), 2, Refusal::NotAllowed),
            (Some(2), 1, Refusal::OwnersPlace),
        ] {
            let refused = pair_as(&mut d, known, 3, &with_address_of(address));
            assert_eq!(refused.unwrap_err(), why);
            assert_eq!(all(&mut d), before);
            // The proof was right, but the try stays counted, and the place for a proof is free.
            assert!(d.count().unwrap() > 0);
            assert_eq!(d.check(), Ok(()));
        }
        // The owner can still get new keys for his own address.
        let proof = prove(&mut d, &kept(1), 1).unwrap();
        let proved = proof.proved().unwrap();
        let own = with_address_of(1);
        let stored = proved.replace_bond(&mut d.storage, &mut d.flash, None, &own);
        assert_eq!(stored, Ok(()));
        // An app that was installed again keeps its address, and another kind of address is another one.
        assert!(pair_as(&mut d, Some(2), 3, &with_address_of(2)).is_ok());
        let mut other = with_address_of(1);
        other[1] ^= 1;
        assert!(pair_as(&mut d, None, 5, &other).is_ok());
        assert_eq!(d.count(), Some(0));
    }
}

/// The keys of the first connection, with the label code, are not those of any later one.
#[test]
fn a_connection_with_the_label_code_and_later_ones_have_other_keys() {
    let mut d = Device::new(&LITE_512K);
    d.pairing.button(d.now);
    d.start(1, 1).unwrap();
    let (answer, now) = app::answer(&mut d.pairing, 1, d.now).unwrap();
    let (confirm, _) = app::Knows::default().confirm(1, &answer).unwrap();
    let mut keys = None;
    let (storage, flash) = (&mut d.storage, &mut d.flash);
    let pairing = &mut d.pairing;
    let paired = pairing.finish(storage, flash, 1, &confirm, &bond(1), &mut keys, now);
    // The app and the device agree on who it is.
    assert_eq!(paired.unwrap().id().0, kept(1).id);
    let keys = keys.unwrap();
    let mut seen = vec![*keys.to_app(), *keys.to_device(), kept(1).key];
    for seed in [1, 2] {
        let proof = prove(&mut d, &kept(1), seed).unwrap();
        let proved = proof.proved().unwrap();
        for key in [*proved.to_app(), *proved.to_device()] {
            assert!(!seen.contains(&key));
            seen.push(key);
        }
    }
}

/// While the second phone is anywhere in its label code, the first one comes back and gets new Bluetooth keys. Neither
/// changes what the other one gets.
#[test]
fn a_phone_comes_back_while_another_one_is_at_its_label_code() {
    // 0 to 3 pieces of the answer, and 4 when it is out.
    for from in 0..=4 {
        for to in from..=4 {
            for mut d in devices() {
                d.pair(1).unwrap();
                d.now += LONGEST_WAIT_MS;
                d.pairing.button(d.now);
                d.start(2, 2).unwrap();
                let mut sent = None;
                let go_on = |d: &mut Device, pieces: usize| {
                    for _ in 0..pieces.min(3) {
                        assert_eq!(d.pairing.answer(2, d.now), Ok(Answer::Again));
                    }
                };
                go_on(&mut d, from);
                if from == 4 {
                    sent = Some(app::answer(&mut d.pairing, 2, d.now).unwrap());
                }

                // The first message of the known phone, more of the other one, and its second message.
                let mut known = KnownPhones::new(DeviceId::from_random(DEVICE).unwrap());
                let app_1 = App::new(&kept(1), b"hello", b"welcome", [7; 32]);
                let mut proof = KnownProof::new(b"hello", b"welcome");
                let fill = |to: &mut [u8]| {
                    to.copy_from_slice(&Rng(5).bytes(64));
                    true
                };
                let first = app_1.first_prove();
                let flash = &mut d.flash;
                let answer = proof.begin(&mut known, &d.storage, flash, &first, fill, d.now);
                if from < 4 {
                    go_on(&mut d, to.min(3) - from);
                    if to == 4 {
                        sent = Some(app::answer(&mut d.pairing, 2, d.now).unwrap());
                    }
                }
                let sure = app_1.second_prove(&answer.unwrap()).unwrap();
                let second = &sure.second_prove;
                let proved = proof.finish(&d.storage, &mut d.flash, second, d.now);
                let proved = proved.unwrap();
                assert_eq!(proved.role(), Role::Owner);
                let stored = proved.replace_bond(&mut d.storage, &mut d.flash, None, &NEW);
                assert_eq!(stored, Ok(()));

                // The try is still counted, and the other phone still ends as the only one.
                assert_eq!(d.count(), Some(1));
                assert!(matches!(d.check(), Err(Refusal::Busy { .. })));
                let (answer, now) =
                    sent.unwrap_or_else(|| app::answer(&mut d.pairing, 2, d.now).unwrap());
                let (confirm, _) = app::Knows::default().confirm(2, &answer).unwrap();
                let (storage, flash) = (&mut d.storage, &mut d.flash);
                let pairing = &mut d.pairing;
                let paired = pairing.finish(storage, flash, 2, &confirm, &bond(2), &mut None, now);
                assert_eq!(paired.unwrap().role(), Role::User);
                d.restart();
                assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
                assert_eq!(comes_back(&mut d, 2), Some(Role::User));
                assert_eq!(all(&mut d)[0].as_ref().unwrap().bond, NEW);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// The label code of a new phone.
    Pair(u8),
    /// That of a known phone whose app is new.
    Again(u8, u8),
    /// New Bluetooth keys after the proof of a known phone.
    Replace(u8),
}

/// Whether the phone hears that it is done.
fn run(d: &mut Device, step: Step) -> bool {
    match step {
        Step::Pair(n) => d.pair(n).is_ok(),
        Step::Again(old, new) => again(d, old, new).is_ok(),
        Step::Replace(n) => {
            let proof = prove(d, &kept(n), 3).unwrap();
            let proved = proof.proved().unwrap();
            let stored = proved.replace_bond(&mut d.storage, &mut d.flash, None, &NEW);
            stored.is_ok()
        }
    }
}

/// Which phones come back, and as what.
fn who(d: &mut Device) -> Vec<(u8, Role)> {
    (1..=4)
        .filter_map(|n| Some((n, comes_back(d, n)?)))
        .collect()
}

/// The power goes at every write and erase. After the next start, exactly the phones from before or from after come
/// back, with their role, and always all of them if the phone heard that it is done.
fn cuts_in(profile: &FlashLayout, full: bool) {
    let mut rng = Rng(2028);
    let mut d = Device::new(profile);
    if full {
        d.fill(256);
    }
    let (mut cuts, mut again, mut old, mut new) = (0, 0, 0, 0);
    for step in [
        Step::Pair(1),
        Step::Pair(2),
        Step::Replace(1),
        Step::Again(2, 3),
    ] {
        let before = who(&mut d);
        let mut whole = d.with(d.flash.clone());
        whole.flash.operations = 0;
        assert!(run(&mut whole, step), "{step:?}");
        let after = who(&mut whole);
        let expected = match step {
            Step::Pair(1) => vec![(1, Role::Owner)],
            Step::Pair(_) | Step::Replace(_) => vec![(1, Role::Owner), (2, Role::User)],
            Step::Again(..) => vec![(1, Role::Owner), (3, Role::User)],
        };
        assert_eq!(after, expected);
        for at in 0..whole.flash.operations {
            for damage in [
                Damage::Nothing,
                Damage::Half,
                Damage::Scrambled(rng.next()),
                Damage::Nearly(rng.next()),
                Damage::Barely(rng.next()),
                Damage::All,
            ] {
                let mut cut = d.with(d.flash.clone());
                cut.flash.left = Some((at, damage));
                let done = run(&mut cut, step);
                cuts += 1;
                let mut check = |mut flash: sim::Sim| {
                    flash.left = None;
                    let mut next = d.with(flash);
                    let found = who(&mut next);
                    let what = format!("{step:?} cut at {at} with {damage:?}: {found:?}");
                    assert!(found == before || found == after, "{what}");
                    assert!(!done || found == after, "{what}");
                    if found == after {
                        new += 1
                    } else {
                        old += 1
                    }
                    // Who did not get in tries again, and comes back then.
                    if found != after {
                        assert!(run(&mut next, step), "{what}");
                        next.restart();
                        assert_eq!(who(&mut next), after, "{what}");
                    }
                };
                // The power goes again at each write of the next start.
                for more in 0.. {
                    let mut flash = cut.flash.clone();
                    flash.left = Some((more, damage));
                    match d.try_restart(flash) {
                        Ok(_) => break,
                        Err((_, flash)) => check(*flash),
                    }
                    again += 1;
                }
                check(cut.flash);
            }
        }
        d = whole;
        d.restart();
    }
    println!(
        "{} {full}: {cuts} cuts, {again} more of a repair, {old} old, {new} new",
        profile.name
    );
    assert!(cuts > 100 && again > 0 && old > 0 && new > 0);
}

#[test]
fn after_a_power_cut_the_phones_from_before_or_after_come_back() {
    PROFILES.iter().for_each(|profile| cuts_in(profile, false));
}

#[test]
fn after_a_power_cut_with_full_flash_the_phones_from_before_or_after_come_back() {
    PROFILES.iter().for_each(|profile| cuts_in(profile, true));
}
