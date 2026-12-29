//! Somebody sits between a phone and the device. He has paired over Bluetooth with both, and passes the proof on. So the
//! device stores **his** Bluetooth keys, at the first pairing or when a known phone gets new ones. The proof cannot
//! cover them, because no app can see them. Later he learns the label code too, and somebody presses the button.
//!
//! **He never becomes the owner like that**, because no label code and no Bluetooth keys give the place of an owner that
//! exists. An owner who lost the phone key does not get it either, and needs a factory reset. With the place of a user,
//! he can still take that, and stays a user.

mod common;
mod known_app;

use auris_chip_esp32::layout::{FlashLayout, LITE_512K};
use auris_pairing::*;
use common::{
    sim::{Damage, Rng, Sim},
    *,
};
use known_app::{Kept, after_label_code, prove};

/// The Bluetooth keys of the relay with the device.
const RELAY: [u8; 40] = [0xEE; 40];
/// Those of the phone of the owner.
const OWNER: [u8; 40] = [1; 40];

/// The button, and a phone with the right code. The Bluetooth keys are those of the connection to the device.
fn pair(d: &mut Device, known: Option<PhoneId>, n: u8, bond: &[u8; 40]) -> Result<Role, Refusal> {
    d.now += LONGEST_WAIT_MS;
    d.pairing.button(d.now);
    d.start_as(n.into(), known, n)?;
    let place = (&mut d.storage, &mut d.flash);
    let paired = app::finish(&mut d.pairing, place, n.into(), n, bond, d.now)?;
    Ok(paired.role())
}

/// The phone whose stored Bluetooth keys are these, as `auris::bluetooth` finds it.
fn known(d: &mut Device, bond: &[u8; 40]) -> Option<PhoneId> {
    let phones = phones(&d.storage, &mut d.flash).unwrap();
    let phone = phones.iter().flatten().find(|phone| phone.bond == *bond);
    phone.map(|phone| phone.id)
}

fn all(d: &mut Device) -> Vec<(PhoneId, Role)> {
    let phones = phones(&d.storage, &mut d.flash).unwrap();
    phones.iter().flatten().map(|p| (p.id, p.role)).collect()
}

fn proof(d: &mut Device, n: u8) -> Option<KnownProof> {
    let kept = Kept {
        device: *app::DEVICE,
        id: id(n).0,
        key: key(n),
    };
    prove(d, &kept, 1)
}

/// The phone comes back with its key.
fn comes_back(d: &mut Device, n: u8) -> Option<Role> {
    proof(d, n)?.proved().map(Proved::role)
}

/// The phone proves its key and gets these Bluetooth keys stored. They are those of a relay if he passed that on.
fn replace(d: &mut Device, n: u8, bond: &[u8; 40]) -> Result<(), Refusal> {
    let proof = proof(d, n).unwrap();
    let proved = proof.proved().unwrap();
    proved.replace_bond(&mut d.storage, &mut d.flash, None, bond)
}

/// Both ways of the relay with the label code, while the device has his Bluetooth keys in the record of the owner: as the
/// phone that the device knows, and as a new one.
fn cannot_take_over(d: &mut Device) {
    let owner = known(d, &RELAY);
    assert_eq!(owner, Some(id(1)));
    let (before, count) = (all(d), d.count());
    let refused = pair(d, owner, 9, &RELAY);
    assert_eq!(refused, Err(Refusal::OwnersPlace));
    // Refused before anything looks at the share, so it is no try.
    assert_eq!(d.count(), count);
    let refused = pair(d, None, 9, &RELAY);
    assert_eq!(refused, Err(Refusal::OwnersPlace));
    assert_eq!(all(d), before);
    assert_eq!(comes_back(d, 1), Some(Role::Owner));
}

#[test]
fn a_relay_at_the_first_pairing_does_not_take_over_later_also_with_the_label_code() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &RELAY), Ok(Role::Owner));
        for _ in 0..2 {
            cannot_take_over(&mut d);
            d.restart();
        }
        // With another pairing over Bluetooth he is a new phone, as everybody with the code.
        assert_eq!(pair(&mut d, None, 2, &[2; 40]), Ok(Role::User));
        cannot_take_over(&mut d);
        // The real owner pairs without him, and the keys of the relay are gone. Those of the owner give nothing either.
        replace(&mut d, 1, &OWNER).unwrap();
        assert_eq!(known(&mut d, &RELAY), None);
        let refused = pair(&mut d, Some(id(1)), 3, &OWNER);
        assert_eq!(refused, Err(Refusal::OwnersPlace));
        assert_eq!(all(&mut d), [(id(1), Role::Owner), (id(2), Role::User)]);
    }
}

#[test]
fn a_relay_at_new_bluetooth_keys_does_not_take_over_also_with_the_label_code() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
        replace(&mut d, 1, &RELAY).unwrap();
        for _ in 0..2 {
            cannot_take_over(&mut d);
            d.restart();
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Restart,
    /// The owner gets new Bluetooth keys through the relay, or without him.
    OwnerThroughRelay,
    OwnerAlone,
    /// The relay has the label code. He uses the Bluetooth keys that the device knows, if it does.
    AsKnown,
    /// The same, but the program does not say that the device knows them.
    AsNew,
    /// He has the code and pairs once more over Bluetooth.
    OtherKeys,
}

/// All orders of these steps, up to `left` of them. The owner's phone is away in all that have none of his steps.
fn orders(d: &mut Device, done: &mut Vec<Step>, left: usize, refused: &mut usize) {
    let phones = all(d);
    let owners = phones.iter().filter(|(_, role)| *role == Role::Owner);
    let owners: Vec<_> = owners.map(|(id, _)| *id).collect();
    assert_eq!(owners, [id(1)], "{done:?}");
    assert_eq!(comes_back(d, 1), Some(Role::Owner), "{done:?}");
    if left == 0 {
        return;
    }
    let n = 10 + done.len() as u8;
    for step in [
        Step::Restart,
        Step::OwnerThroughRelay,
        Step::OwnerAlone,
        Step::AsKnown,
        Step::AsNew,
        Step::OtherKeys,
    ] {
        // This is a restart too, so `Step::Restart` makes a second one.
        let mut next = d.with(d.flash.clone());
        done.push(step);
        let result = match step {
            Step::Restart => {
                next.restart();
                Ok(Role::User)
            }
            Step::OwnerThroughRelay => replace(&mut next, 1, &RELAY).map(|()| Role::User),
            Step::OwnerAlone => replace(&mut next, 1, &OWNER).map(|()| Role::User),
            Step::AsKnown => {
                let known = known(&mut next, &RELAY);
                pair(&mut next, known, n, &RELAY)
            }
            Step::AsNew => pair(&mut next, None, n, &RELAY),
            Step::OtherKeys => pair(&mut next, None, n, &[n; 40]),
        };
        match result {
            Ok(role) => assert_eq!(role, Role::User, "{done:?}"),
            Err(Refusal::OwnersPlace) => *refused += 1,
            // The relay is a user already, and has the address himself.
            Err(why) => assert_eq!(why, Refusal::NotAllowed, "{done:?}"),
        }
        orders(&mut next, done, left - 1, refused);
        done.pop();
    }
}

#[test]
fn a_relay_does_not_take_over_in_any_order() {
    for first in [&RELAY, &OWNER] {
        let mut d = Device::new(&LITE_512K);
        assert_eq!(pair(&mut d, None, 1, first), Ok(Role::Owner));
        let mut refused = 0;
        orders(&mut d, &mut Vec::new(), 4, &mut refused);
        assert!(refused > 100, "{refused}");
    }
}

/// `Pairing::start` said yes to a new phone, and then its Bluetooth address becomes that of the owner. So
/// `Pairing::finish` has to look again.
#[test]
fn keys_that_the_owner_gets_during_the_proof_do_not_give_his_place() {
    for answered in [false, true] {
        for mut d in devices() {
            assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
            d.now += LONGEST_WAIT_MS;
            d.pairing.button(d.now);
            d.start_as(2, None, 2).unwrap();
            let mut answer = None;
            if answered {
                answer = Some(app::answer(&mut d.pairing, 2, d.now).unwrap());
                d.now = answer.unwrap().1;
            }
            replace(&mut d, 1, &RELAY).unwrap();
            let (answer, now) =
                answer.unwrap_or_else(|| app::answer(&mut d.pairing, 2, d.now).unwrap());
            let (confirm, _) = app::Knows::default().confirm(2, &answer).unwrap();
            let mut keys = None;
            let (storage, flash) = (&mut d.storage, &mut d.flash);
            let pairing = &mut d.pairing;
            let refused = pairing.finish(storage, flash, 2, &confirm, &RELAY, &mut keys, now);
            assert_eq!(refused.unwrap_err(), Refusal::OwnersPlace);
            assert!(keys.is_none());
            // The try stays counted, and the record is as the replacement left it.
            assert_eq!(d.count(), Some(1));
            assert_eq!(all(&mut d), [(id(1), Role::Owner)]);
            assert_eq!(known(&mut d, &RELAY), Some(id(1)));
            // The proof is over, and its place is free.
            d.now = now;
            assert_eq!(d.check(), Ok(()));
        }
    }
}

/// The power goes at every write and erase of `run`, with six kinds of damage, and again at each one of the next start.
/// `check` looks at every device after that.
fn cuts(d: &Device, rng: &mut Rng, run: fn(&mut Device), check: &mut dyn FnMut(Device)) {
    let mut whole = d.with(d.flash.clone());
    whole.flash.operations = 0;
    run(&mut whole);
    assert!(whole.flash.operations > 0);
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
            run(&mut cut);
            let mut look = |mut flash: Sim| {
                flash.left = None;
                check(d.with(flash));
            };
            for more in 0.. {
                let mut flash = cut.flash.clone();
                flash.left = Some((more, damage));
                match d.try_restart(flash) {
                    Ok(_) => break,
                    Err((_, flash)) => look(*flash),
                }
            }
            look(cut.flash);
        }
    }
}

fn power_cuts_in(profile: &FlashLayout) {
    let mut rng = Rng(2029);
    let empty = Device::new(profile);
    // The first pairing through the relay. Either nobody is the owner yet, or the relay cannot take over.
    let first = |d: &mut Device| _ = pair(d, None, 1, &RELAY);
    let (mut nobody, mut owner) = (0, 0);
    // The app and its key exist, also before the first cut.
    first(&mut empty.with(empty.flash.clone()));
    cuts(&empty, &mut rng, first, &mut |mut d| {
        if all(&mut d).is_empty() {
            nobody += 1;
        } else {
            cannot_take_over(&mut d);
            owner += 1;
        }
    });
    assert!(nobody > 0 && owner > 0);

    // New Bluetooth keys through him.
    let mut d = Device::new(profile);
    assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
    let (mut old, mut new) = (0, 0);
    let through = |d: &mut Device| _ = replace(d, 1, &RELAY);
    cuts(&d, &mut rng, through, &mut |mut d| {
        if known(&mut d, &RELAY).is_some() {
            cannot_take_over(&mut d);
            new += 1;
        } else {
            let refused = pair(&mut d, Some(id(1)), 9, &OWNER);
            assert_eq!(refused, Err(Refusal::OwnersPlace));
            assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
            old += 1;
        }
    });
    assert!(old > 0 && new > 0);

    // His own tries: with the keys of the owner's record, and as a new phone.
    replace(&mut d, 1, &RELAY).unwrap();
    let as_new = |d: &mut Device| _ = pair(d, None, 9, &RELAY);
    let other = |d: &mut Device| _ = pair(d, None, 9, &[2; 40]);
    for run in [as_new, other] {
        cuts(&d, &mut rng, run, &mut |mut d| cannot_take_over(&mut d));
    }
    let mut asked = d.with(d.flash.clone());
    asked.flash.operations = 0;
    let refused = pair(&mut asked, Some(id(1)), 9, &RELAY);
    assert_eq!(refused, Err(Refusal::OwnersPlace));
    // Nothing is written, so no cut can change anything there.
    assert_eq!(asked.flash.operations, 0);
}

#[test]
fn a_relay_does_not_take_over_after_a_power_cut() {
    PROFILES.iter().for_each(power_cuts_in);
}

/// The owner's app was installed again, so nobody has the phone key any more. With four phones the device could not even
/// take a new one, but it still says what the reason is.
#[test]
fn a_factory_reset_is_the_way_out_for_an_owner_without_the_phone_key() {
    for bond in [&RELAY, &OWNER] {
        for users in [0, 3] {
            for mut d in devices() {
                assert_eq!(pair(&mut d, None, 1, bond), Ok(Role::Owner));
                for n in 2..2 + users {
                    assert_eq!(pair(&mut d, None, n, &[n; 40]), Ok(Role::User));
                }
                let before = all(&mut d);
                let refused = pair(&mut d, Some(id(1)), 5, bond);
                assert_eq!(refused, Err(Refusal::OwnersPlace));
                assert_eq!(all(&mut d), before);

                d.reset().unwrap();
                d.restart();
                let keys = &d.flash.data[d.pairing_keys()];
                assert!(!keys.windows(40).any(|bytes| bytes == bond));
                assert_eq!(known(&mut d, bond), None);
                assert_eq!(comes_back(&mut d, 1), None);
                assert_eq!(pair(&mut d, None, 5, &OWNER), Ok(Role::Owner));
                assert_eq!(comes_back(&mut d, 5), Some(Role::Owner));
                // The relay is a stranger now.
                assert_eq!(pair(&mut d, None, 6, &RELAY), Ok(Role::User));
            }
        }
    }
}

/// With the code, the relay can take the place of a user. He gets no more than anybody with the code, except that a full
/// list does not stop him, and that the real user is gone.
#[test]
fn a_relay_can_take_the_place_of_a_user_and_stays_a_user() {
    for at_first in [true, false] {
        for mut d in devices() {
            assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
            for n in 2..=4 {
                let through = at_first && n == 2;
                let bond = if through { RELAY } else { [n; 40] };
                assert_eq!(pair(&mut d, None, n, &bond), Ok(Role::User));
            }
            if !at_first {
                replace(&mut d, 2, &RELAY).unwrap();
            }
            assert_eq!(pair(&mut d, None, 5, &[5; 40]), Err(Refusal::NotAllowed));
            let user = known(&mut d, &RELAY);
            assert_eq!(user, Some(id(2)));
            assert_eq!(pair(&mut d, user, 5, &RELAY), Ok(Role::User));
            assert_eq!(comes_back(&mut d, 2), None);
            assert_eq!(comes_back(&mut d, 5), Some(Role::User));
            assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
            // The way out for the real user: the owner removes the others, and he pairs again.
            d.forget_others(&id(1)).unwrap();
            assert_eq!(pair(&mut d, None, 6, &[2; 40]), Ok(Role::User));
            assert_eq!(all(&mut d), [(id(1), Role::Owner), (id(6), Role::User)]);
        }
    }
}

/// Without a relay, the label code alone never takes the place of the owner.
#[test]
fn somebody_who_only_has_the_label_code_becomes_a_user() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
        let nobody = known(&mut d, &RELAY);
        assert_eq!(nobody, None);
        assert_eq!(pair(&mut d, nobody, 2, &RELAY), Ok(Role::User));
        assert_eq!(all(&mut d), [(id(1), Role::Owner), (id(2), Role::User)]);
    }
}

/// What the app of phone `n` has stored before its last message gets it in.
fn comes_back_as_paired(d: &mut Device, n: u8) -> Option<Role> {
    prove(d, &after_label_code(n), 1)?
        .proved()
        .map(Proved::role)
}

/// The first phone is stored, and the connection breaks before `Proved`. A relay or a strong radio can do that on purpose.
/// The app has stored its key and the ID of the device before, so it comes back as the owner, without the label and
/// without a reset. The label code still does not give that place, whatever Bluetooth says about the phone. An app that has
/// lost its key needs the factory reset. A user can use the key or the label.
#[test]
fn a_first_phone_that_never_heard_the_answer_comes_back_with_its_key() {
    for restarts in [false, true] {
        for mut d in devices() {
            // It has the key, but this device does not know it yet.
            assert_eq!(comes_back_as_paired(&mut d, 1), None);
            assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
            if restarts {
                d.restart();
            }
            assert_eq!(comes_back_as_paired(&mut d, 1), Some(Role::Owner));
            let same = known(&mut d, &OWNER);
            assert_eq!(same, Some(id(1)));
            for known in [same, None] {
                let again = pair(&mut d, known, 2, &OWNER);
                assert_eq!(again, Err(Refusal::OwnersPlace));
            }
            // Its app has this key as well now, and it is worth nothing.
            assert_eq!(comes_back_as_paired(&mut d, 2), None);
            assert_eq!(all(&mut d), [(id(1), Role::Owner)]);

            // The answer to the second phone is lost too.
            assert_eq!(pair(&mut d, None, 3, &[3; 40]), Ok(Role::User));
            assert_eq!(comes_back_as_paired(&mut d, 3), Some(Role::User));
            let same = known(&mut d, &[3; 40]);
            assert_eq!(pair(&mut d, same, 4, &[3; 40]), Ok(Role::User));
            assert_eq!(comes_back_as_paired(&mut d, 3), None);
            assert_eq!(comes_back_as_paired(&mut d, 1), Some(Role::Owner));

            // The app of the owner has lost its key.
            d.reset().unwrap();
            d.restart();
            assert_eq!(pair(&mut d, None, 5, &OWNER), Ok(Role::Owner));
        }
    }
}

/// The same through a relay who drops `Proved`. The device knows his address and not that of the phone. With the button and a
/// new pairing over Bluetooth, the app proves its key and is the owner, and the keys of the relay are gone.
#[test]
fn a_relay_who_drops_the_answer_does_not_lock_the_owner_out() {
    for tries_the_label_first in [false, true] {
        for mut d in devices() {
            assert_eq!(pair(&mut d, None, 1, &RELAY), Ok(Role::Owner));
            if tries_the_label_first {
                // It gets in as a user, so the app tries its older key too, and removes that user.
                assert_eq!(pair(&mut d, None, 2, &OWNER), Ok(Role::User));
                assert_eq!(d.forget_others(&id(2)), Err(Refusal::NotAllowed));
                assert_eq!(comes_back_as_paired(&mut d, 1), Some(Role::Owner));
                assert_eq!(replace(&mut d, 1, &OWNER), Err(Refusal::NotAllowed));
                d.forget_others(&id(1)).unwrap();
            }
            assert_eq!(comes_back_as_paired(&mut d, 1), Some(Role::Owner));
            assert_eq!(replace(&mut d, 1, &OWNER), Ok(()));
            assert_eq!(known(&mut d, &RELAY), None);
            assert_eq!(all(&mut d), [(id(1), Role::Owner)]);
        }
    }
}

/// The relay passes everything on with his own Bluetooth keys, but he holds the last message of the app back until the app
/// has tried its key.
fn pairs_with_the_last_message_held(d: &mut Device, n: u8) -> Role {
    d.now += LONGEST_WAIT_MS;
    d.pairing.button(d.now);
    d.start_as(n.into(), None, n).unwrap();
    let (answer, now) = app::answer(&mut d.pairing, n.into(), d.now).unwrap();
    let (held, _) = app::Knows::default().confirm(n, &answer).unwrap();
    assert_eq!(comes_back_as_paired(d, n), None);
    // While he waits, nobody else can use the label.
    let other = d.start_as(30, None, 30);
    assert!(matches!(other, Err(Refusal::Busy { .. })));

    let place = (&mut d.storage, &mut d.flash);
    let stored = app::last(&mut d.pairing, place, n.into(), (n, &held), &RELAY, now);
    // Pairing is closed after that.
    assert_eq!(d.start_as(30, None, 30), Err(Refusal::Closed));
    stored.unwrap().role()
}

/// So the first phone is the owner without knowing it, and with the button it would be a user. The app has to try its key
/// once more.
#[test]
fn a_relay_who_holds_the_last_message_back_does_not_lock_the_owner_out() {
    for mut d in devices() {
        assert_eq!(pairs_with_the_last_message_held(&mut d, 1), Role::Owner);
        assert_eq!(comes_back_as_paired(&mut d, 1), Some(Role::Owner));
        assert_eq!(replace(&mut d, 1, &OWNER), Ok(()));
        assert_eq!(all(&mut d), [(id(1), Role::Owner)]);
    }
}

/// The same with a later phone. The label says `NotAllowed`, because the list is full now, or because he claimed the address
/// of the phone. The key gets it in all the same.
#[test]
fn a_relay_who_holds_the_last_message_back_does_not_lock_a_user_out() {
    for users_before in 0..=2 {
        for mut d in devices() {
            assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
            for n in 2..2 + users_before {
                assert_eq!(pair(&mut d, None, n, &[n; 40]), Ok(Role::User));
            }
            let n = 2 + users_before;
            assert_eq!(pairs_with_the_last_message_held(&mut d, n), Role::User);
            d.pairing.button(d.now);
            let own_address = Some(usize::from(n) - 1);
            assert_eq!(d.check_at(own_address), Err(Refusal::NotAllowed));
            let is_full = users_before == 2;
            assert_eq!(d.check().is_err(), is_full);
            assert_eq!(comes_back_as_paired(&mut d, n), Some(Role::User));
            assert_eq!(comes_back_as_paired(&mut d, 1), Some(Role::Owner));
        }
    }
}

/// Flash reports an error while the first phone is stored. The phone hears `Failed`, but it may be the owner all the
/// same. Its key shows that: either it is in, or the label still makes it the owner.
#[test]
fn a_first_phone_that_heard_failed_is_the_owner_or_can_become_it() {
    let (mut free, mut stored) = (0, 0);
    for d in devices() {
        for at in 0.. {
            let mut d = d.with(d.flash.clone());
            d.now += LONGEST_WAIT_MS;
            d.pairing.button(d.now);
            d.start_as(1, None, 1).unwrap();
            d.flash.fail_once = Some(at);
            let place = (&mut d.storage, &mut d.flash);
            let paired = app::finish(&mut d.pairing, place, 1, 1, &OWNER, d.now);
            let is_over = d.flash.fail_once.take().is_some();
            if is_over {
                break;
            }
            match paired {
                Ok(paired) => assert_eq!(paired.role(), Role::Owner),
                Err(why) => {
                    assert_eq!(why, Refusal::Failed);
                    d.restart();
                    let is_stored = !all(&mut d).is_empty();
                    let key = comes_back_as_paired(&mut d, 1);
                    let again = pair(&mut d, None, 2, &OWNER);
                    if is_stored {
                        assert_eq!(key, Some(Role::Owner));
                        assert_eq!(again, Err(Refusal::OwnersPlace));
                        stored += 1;
                    } else {
                        assert_eq!(key, None);
                        assert_eq!(again, Ok(Role::Owner));
                        free += 1;
                    }
                }
            }
        }
    }
    println!("{free} times free, {stored} times stored");
    assert!(free > 0 && stored > 0);
}

/// The phone has forgotten the device in its Bluetooth settings, and the data of the app is gone. So Bluetooth only knows
/// its address. The person hears the real reason before typing, also if the list is full, and no try is counted.
#[test]
fn an_owner_whose_address_is_all_that_is_left_hears_the_real_reason() {
    for users in 0..=3 {
        for mut d in devices() {
            assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
            for n in 2..2 + users {
                assert_eq!(pair(&mut d, None, n, &[n; 40]), Ok(Role::User));
            }
            let (before, count) = (all(&mut d), d.count());
            d.pairing.button(d.now);
            assert_eq!(d.check_at(Some(0)), Err(Refusal::OwnersPlace));
            assert_eq!(d.start_at(9, 0, 9), Err(Refusal::OwnersPlace));
            // The address of a user is another reason. A place without a phone is none.
            for place in 1..PHONES {
                let is_free = place > usize::from(users);
                let expected = if is_free {
                    Ok(())
                } else {
                    Err(Refusal::NotAllowed)
                };
                assert_eq!(d.check_at(Some(place)), expected);
            }
            // Without the word of Bluetooth, a full list is the reason that comes first.
            let new = if users == 3 {
                Err(Refusal::NotAllowed)
            } else {
                Ok(())
            };
            assert_eq!(d.check(), new);
            assert_eq!((all(&mut d), d.count()), (before, count));
        }
    }
}

/// A relay chose the address in the record of the owner, and took that of somebody else. That phone was never the
/// owner, and still gets `OwnersPlace`. The owner helps without a reset, with new Bluetooth keys.
#[test]
fn owners_place_can_meet_a_phone_that_was_never_the_owner() {
    let stranger = [7; 40];
    let mut address = RELAY;
    address[1..8].copy_from_slice(&stranger[1..8]);
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
        replace(&mut d, 1, &address).unwrap();
        let refused = pair(&mut d, None, 7, &stranger);
        assert_eq!(refused, Err(Refusal::OwnersPlace));
        replace(&mut d, 1, &OWNER).unwrap();
        assert_eq!(pair(&mut d, None, 7, &stranger), Ok(Role::User));
        assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
    }
}

/// The first pairing was relayed, so the device does not know the real address of the owner. Somebody with the label code
/// takes that address as a user. Then the owner gets no new Bluetooth keys, until he removes the others.
#[test]
fn an_owner_gets_his_address_back_by_removing_the_others() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &RELAY), Ok(Role::Owner));
        assert_eq!(pair(&mut d, None, 2, &OWNER), Ok(Role::User));
        assert_eq!(replace(&mut d, 1, &OWNER), Err(Refusal::NotAllowed));
        assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
        d.forget_others(&id(1)).unwrap();
        assert_eq!(replace(&mut d, 1, &OWNER), Ok(()));
        assert_eq!(comes_back(&mut d, 1), Some(Role::Owner));
        assert_eq!(known(&mut d, &RELAY), None);
    }
}
