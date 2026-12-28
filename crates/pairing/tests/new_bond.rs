//! The new Bluetooth keys of a known phone after its proof: who may replace them, and a power cut at every write
//! and erase of it.

mod common;
mod known_app;

use auris_chip_esp32::layout::FlashLayout;
use auris_pairing::*;
use auris_storage::{Error, Kind};
use common::{
    sim::{Damage, Rng},
    *,
};
use known_app::{App, Kept, all, pair, phone};

const NEW: [u8; 40] = [0x11; 40];

/// The proof of this phone, up to the end.
fn prove(d: &mut Device, n: u8) -> KnownProof {
    let phone = phone(n, Role::User);
    let device = [0xD1; 16];
    let kept = Kept {
        device,
        id: phone.id.0,
        key: phone.key,
    };
    let app = App::new(&kept, b"hello", b"welcome", [n; 32]);
    let mut known = KnownPhones::new(DeviceId::from_random(device).unwrap());
    let mut proof = KnownProof::new(b"hello", b"welcome");
    let fill = |to: &mut [u8]| {
        to.copy_from_slice(&Rng(n.into()).bytes(64));
        true
    };
    let first = app.first_prove();
    let answer = proof.begin(&mut known, &d.storage, &mut d.flash, &first, fill, d.now);
    let sure = app.second_prove(&answer.unwrap()).unwrap();
    let second = sure.second_prove;
    let proved = proof.finish(&d.storage, &mut d.flash, &second, d.now);
    proved.unwrap();
    proof
}

fn replace(
    d: &mut Device,
    proof: &KnownProof,
    taken: Option<usize>,
    bond: &[u8; 40],
) -> Result<(), Refusal> {
    let proved = proof.proved().unwrap();
    proved.replace_bond(&mut d.storage, &mut d.flash, taken, bond)
}

#[test]
fn only_the_bluetooth_keys_of_this_phone_change() {
    for mut d in devices() {
        for n in 1..=4 {
            pair(&mut d, n);
        }
        let old = phone(3, Role::User).bond;
        let proof = prove(&mut d, 3);
        let mut expected = all(&mut d);
        let count = d.count();
        // The place of another phone, for a new address and for its own.
        for taken in [0, 1, 3, 4] {
            let refused = replace(&mut d, &proof, Some(taken), &NEW);
            assert_eq!(refused, Err(Refusal::NotAllowed));
            assert_eq!(all(&mut d), expected);
        }
        let holds = |d: &Device, bond: &[u8; 40]| {
            let keys = &d.flash.data[d.pairing_keys()];
            keys.windows(40).any(|bytes| bytes == bond)
        };
        assert!(holds(&d, &old));
        for (taken, bond) in [(None, [0x22; 40]), (Some(2), NEW)] {
            replace(&mut d, &proof, taken, &bond).unwrap();
            expected[2].as_mut().unwrap().bond = bond;
            assert_eq!(all(&mut d), expected);
        }
        assert!(holds(&d, &NEW) && !holds(&d, &old) && !holds(&d, &[0x22; 40]));
        // The address of another phone, also if Bluetooth did not say so. The rest of the keys does not matter.
        for other in [0, 1, 3] {
            let mut bond = NEW;
            bond[1..8].copy_from_slice(&expected[other].as_ref().unwrap().bond[1..8]);
            for taken in [None, Some(2)] {
                let refused = replace(&mut d, &proof, taken, &bond);
                assert_eq!(refused, Err(Refusal::NotAllowed));
            }
            assert_eq!(all(&mut d), expected);
            // Another kind of address is another address.
            let mut d = d.with(d.flash.clone());
            bond[1] ^= 1;
            assert_eq!(replace(&mut d, &proof, None, &bond), Ok(()));
        }
        // The same again writes nothing.
        d.flash.operations = 0;
        replace(&mut d, &proof, Some(2), &NEW).unwrap();
        assert_eq!((d.flash.operations, d.count()), (0, count));
        d.restart();
        assert_eq!(all(&mut d), expected);
        // The phone key stays, so the phone can prove itself again.
        assert_eq!(prove(&mut d, 3).proved().unwrap().role(), Role::User);
    }
}

/// Whether a phone with these Bluetooth keys may try the label code now, to take the place of a known one. With
/// `None`, a new phone.
fn may_take(d: &mut Device, bond: Option<&[u8; 40]>) -> Result<(), Refusal> {
    let phones = all(d);
    let mut known = phones.iter().flatten();
    let known = bond.map(|bond| known.find(|p| p.bond == *bond).unwrap().id);
    d.now += LONGEST_WAIT_MS;
    d.pairing.button(d.now);
    d.pairing.check(&d.storage, &mut d.flash, known, d.now)
}

/// Somebody has paired with the phone and with the device, and passes the proof on unchanged. **His Bluetooth keys
/// are stored then, which nothing here can notice.** But they must not make him the owner, also if he knows the
/// label code later.
#[test]
fn a_relay_gets_his_bluetooth_keys_stored_and_does_not_become_the_owner() {
    const RELAY: [u8; 40] = [0xEE; 40];
    for mut d in devices() {
        pair(&mut d, 1);
        pair(&mut d, 2);
        // The app was installed again, and the Bluetooth keys are still those from the label code.
        for n in [1, 2] {
            let bond = phone(n, Role::User).bond;
            // Storing what is there already changes nothing.
            let proof = prove(&mut d, n);
            replace(&mut d, &proof, None, &bond).unwrap();
            assert_eq!(may_take(&mut d, Some(&bond)), Ok(()));
        }
        // `prove` hands over all bytes between app and device as they are, which is all that a relay does.
        let proof = prove(&mut d, 1);
        replace(&mut d, &proof, None, &RELAY).unwrap();
        for _ in 0..2 {
            assert_eq!(all(&mut d)[0].as_ref().unwrap().bond, RELAY);
            assert_eq!(may_take(&mut d, Some(&RELAY)), Err(Refusal::NotAllowed));
            // The same keys again do not clear the mark.
            replace(&mut d, &proof, Some(0), &RELAY).unwrap();
            d.restart();
        }
        assert_eq!(all(&mut d)[0].as_ref().unwrap().role, Role::Owner);
        // Without them he is a new phone, and becomes a user.
        assert_eq!(may_take(&mut d, None), Ok(()));
        // The real phone still has its key. Once it pairs without him, his keys are gone.
        let proof = prove(&mut d, 1);
        assert_eq!(proof.proved().unwrap().role(), Role::Owner);
        replace(&mut d, &proof, None, &NEW).unwrap();
        assert!(all(&mut d).iter().flatten().all(|p| p.bond != RELAY));
        assert_eq!(may_take(&mut d, Some(&NEW)), Err(Refusal::NotAllowed));
        // A user keeps his place, because he takes nothing over from the owner.
        let proof = prove(&mut d, 2);
        replace(&mut d, &proof, None, &RELAY).unwrap();
        assert_eq!(may_take(&mut d, Some(&RELAY)), Ok(()));
    }
}

#[test]
fn a_phone_that_is_gone_since_its_proof_is_not_stored_again() {
    for mut d in devices() {
        for n in 1..=3 {
            pair(&mut d, n);
        }
        let owner = prove(&mut d, 1);
        let user = prove(&mut d, 2);
        d.forget_others(&PhoneId([1; 16])).unwrap();
        // Another phone is in its place now.
        pair(&mut d, 4);
        let before = all(&mut d);
        for taken in [None, Some(1)] {
            let refused = replace(&mut d, &user, taken, &NEW);
            assert_eq!(refused, Err(Refusal::NotProved));
        }
        assert_eq!(all(&mut d), before);
        d.reset().unwrap();
        let refused = replace(&mut d, &owner, None, &NEW);
        assert_eq!(refused, Err(Refusal::NotProved));
        assert_eq!(all(&mut d), [const { None }; PHONES]);
        // A reset that is not finished.
        pair(&mut d, 1);
        let owner = prove(&mut d, 1);
        let failed = d
            .pairing
            .reset(&mut d.storage, &mut d.flash, |_, _| Err(Error::Full));
        assert_eq!(failed, Err(Error::Full));
        let refused = replace(&mut d, &owner, None, &NEW);
        assert_eq!(refused, Err(Refusal::Failed));
    }
}

/// How many cuts, and how many of the writes and erases were followed by the old and by the new keys.
fn cuts_in(profile: &FlashLayout, full: bool) {
    let mut rng = Rng(2027);
    let mut d = Device::new(profile);
    for n in 1..=4 {
        pair(&mut d, n);
    }
    if full {
        d.fill(256);
    }
    let (mut cuts, mut again, mut old, mut new) = (0, 0, 0, 0);
    // The owner and a user.
    for n in [1, 3] {
        let place = usize::from(n) - 1;
        let proof = prove(&mut d, n);
        let before = all(&mut d);
        let mut after = before.clone();
        after[place].as_mut().unwrap().bond = NEW;
        let mut whole = d.with(d.flash.clone());
        whole.flash.operations = 0;
        replace(&mut whole, &proof, Some(place), &NEW).unwrap();
        assert_eq!(all(&mut whole), after);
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
                let done = replace(&mut cut, &proof, Some(place), &NEW);
                cuts += 1;
                let mut check = |mut flash: sim::Sim| {
                    flash.left = None;
                    let mut next = d.with(flash);
                    let found = all(&mut next);
                    assert!(found == before || found == after, "cut at {at} {damage:?}");
                    // If the phone heard that it is done, it is.
                    assert!(done.is_err() || found == after);
                    // The new keys are never there without the mark that they are new.
                    let bond = found[place].as_ref().unwrap().bond;
                    let may = may_take(&mut next, Some(&bond));
                    let is_marked = found == after && n == 1;
                    assert_eq!(may == Err(Refusal::NotAllowed), is_marked);
                    if found == after {
                        new += 1;
                    } else {
                        old += 1;
                    }
                    assert!(next.flash.neighbours_are_untouched());
                    assert!(!next.storage.has_lost(Kind::Pairing));
                    // It can always prove itself, and try again.
                    let proof = prove(&mut next, n);
                    replace(&mut next, &proof, Some(place), &NEW).unwrap();
                    assert_eq!(all(&mut next), after);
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
    }
    println!(
        "{} {full}: {cuts} cuts, {again} more of a repair, {old} old, {new} new",
        profile.name
    );
    assert!(cuts > 50 && again > 0 && old > 0 && new > 0);
}

#[test]
fn cuts_leave_the_old_or_the_new_keys() {
    for profile in &PROFILES {
        cuts_in(profile, false);
    }
}

#[test]
fn cuts_leave_the_old_or_the_new_keys_with_full_flash() {
    for profile in &PROFILES {
        cuts_in(profile, true);
    }
}
