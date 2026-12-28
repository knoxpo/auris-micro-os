//! Somebody sits between a phone and the device. He has paired over Bluetooth with both, and passes the proof on. So the
//! device stores **his** Bluetooth keys. The proof cannot cover them, because no app can see them. This shows what
//! that gives him later, if he also has the label code:
//!
//! - **At the first pairing of the owner: the place of the owner.** That is a known weakness and not a rule that somebody
//!   wants: "Known weaknesses" in proposals/connect-pairing.md.
//! - When a known phone gets new Bluetooth keys: nothing of the owner, because the record says that its keys were replaced.
//!   `new_bond.rs` has the rest about that.

mod common;
mod known_app;

use auris_pairing::*;
use common::{Device, app, devices, id, phones};
use known_app::{Kept, prove};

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

/// The phone proves its key and gets these Bluetooth keys stored. They are those of a relay if he passed that on.
fn replace(d: &mut Device, n: u8, bond: &[u8; 40]) {
    let kept = Kept {
        device: [0xD1; 16],
        id: id(n).0,
        key: common::key(n),
    };
    let proof = prove(d, &kept, 1).unwrap();
    let proved = proof.proved().unwrap();
    let stored = proved.replace_bond(&mut d.storage, &mut d.flash, None, bond);
    stored.unwrap();
}

#[test]
fn a_relay_at_the_first_pairing_takes_over_later_if_he_also_has_the_label_code() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &RELAY), Ok(Role::Owner));
        let owner = known(&mut d, &RELAY);
        assert_eq!(owner, Some(id(1)));

        // Without the code he gets nothing, although the device knows his keys.
        d.now += LONGEST_WAIT_MS;
        d.pairing.button(d.now);
        d.start_as(2, owner, 2).unwrap();
        d.fail(2);
        assert_eq!(all(&mut d), [(id(1), Role::Owner)]);

        // With it, he is the owner, and the real one is gone.
        assert_eq!(pair(&mut d, owner, 2, &RELAY), Ok(Role::Owner));
        assert_eq!(all(&mut d), [(id(2), Role::Owner)]);
    }
}

/// The other way for a relay: the owner has paired without him, and later gets new Bluetooth keys through him.
#[test]
fn a_relay_at_new_bluetooth_keys_does_not_take_over_also_with_the_label_code() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
        replace(&mut d, 1, &RELAY);
        for _ in 0..2 {
            let owner = known(&mut d, &RELAY);
            assert_eq!(owner, Some(id(1)));
            let count = d.count();
            let refused = pair(&mut d, owner, 2, &RELAY);
            assert_eq!(refused, Err(Refusal::NotAllowed));
            // It is refused before anything looks at the share, so it is no try.
            assert_eq!(d.count(), count);
            assert_eq!(all(&mut d), [(id(1), Role::Owner)]);
            d.restart();
        }
        // With another pairing over Bluetooth he is a new phone, as everybody with the code.
        assert_eq!(pair(&mut d, None, 2, &[2; 40]), Ok(Role::User));
        assert_eq!(all(&mut d), [(id(1), Role::Owner), (id(2), Role::User)]);
        // The real owner pairs without him. That does not give his Bluetooth keys the place back either.
        replace(&mut d, 1, &OWNER);
        assert_eq!(known(&mut d, &RELAY), None);
        let refused = pair(&mut d, Some(id(1)), 3, &OWNER);
        assert_eq!(refused, Err(Refusal::NotAllowed));
    }
}

/// `Pairing::start` said yes, and then the keys are replaced. So `Pairing::finish` has to look again.
#[test]
fn keys_that_are_replaced_during_the_proof_do_not_give_the_place_of_the_owner() {
    for answered in [false, true] {
        for mut d in devices() {
            assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
            d.now += LONGEST_WAIT_MS;
            d.pairing.button(d.now);
            d.start_as(2, Some(id(1)), 2).unwrap();
            let mut answer = None;
            if answered {
                answer = Some(app::answer(&mut d.pairing, 2, d.now).unwrap());
                d.now = answer.unwrap().1;
            }
            replace(&mut d, 1, &RELAY);
            let (answer, now) =
                answer.unwrap_or_else(|| app::answer(&mut d.pairing, 2, d.now).unwrap());
            let (confirm, _) = app::Knows::default().confirm(2, &answer).unwrap();
            let mut keys = None;
            let (storage, flash) = (&mut d.storage, &mut d.flash);
            let pairing = &mut d.pairing;
            let refused = pairing.finish(storage, flash, 2, &confirm, &OWNER, &mut keys, now);
            assert_eq!(refused.unwrap_err(), Refusal::NotAllowed);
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

/// A user takes nothing over from the owner, so his place can go to replaced keys. With the code it could be had anyway.
#[test]
fn replaced_keys_can_take_the_place_of_a_user_and_stay_a_user() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &OWNER), Ok(Role::Owner));
        assert_eq!(pair(&mut d, None, 2, &[2; 40]), Ok(Role::User));
        replace(&mut d, 2, &RELAY);
        let user = known(&mut d, &RELAY);
        assert_eq!(pair(&mut d, user, 3, &RELAY), Ok(Role::User));
        assert_eq!(all(&mut d), [(id(1), Role::Owner), (id(3), Role::User)]);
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
