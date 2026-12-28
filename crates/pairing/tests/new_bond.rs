//! The new Bluetooth keys of a known phone after its proof: who may replace them, and a power cut at every write
//! and erase of it.

mod app;
mod common;

use app::{App, Kept};
use auris_chip_esp32::layout::FlashLayout;
use auris_pairing::*;
use auris_storage::{Error, Kind};
use common::{
    sim::{Damage, Rng},
    *,
};

const NEW: [u8; 40] = [0x11; 40];

/// The proof of this phone, up to the end.
fn prove(d: &mut Device, n: u8) -> KnownProof {
    let Proof { id, key, .. } = proof(n);
    let device = [0xD1; 16];
    let kept = Kept {
        device,
        id: id.0,
        key,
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

/// All that is stored of all phones.
fn all(d: &mut Device) -> [Option<Phone>; PHONES] {
    phones(&d.storage, &mut d.flash).unwrap()
}

#[test]
fn only_the_bluetooth_keys_of_this_phone_change() {
    for mut d in devices() {
        for n in 1..=4 {
            d.pair(n).unwrap();
        }
        let old = proof(3).bond;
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

#[test]
fn a_phone_that_is_gone_since_its_proof_is_not_stored_again() {
    for mut d in devices() {
        for n in 1..=3 {
            d.pair(n).unwrap();
        }
        let owner = prove(&mut d, 1);
        let user = prove(&mut d, 2);
        d.forget_others(&id(1)).unwrap();
        // Another phone is in its place now.
        d.pair(4).unwrap();
        let before = all(&mut d);
        for taken in [None, Some(1)] {
            let refused = replace(&mut d, &user, taken, &NEW);
            assert_eq!(refused, Err(Refusal::NotProved));
        }
        assert_eq!(all(&mut d), before);
        d.reset().unwrap();
        let refused = replace(&mut d, &owner, None, &NEW);
        assert_eq!(refused, Err(Refusal::NotProved));
        assert_eq!(d.phones(), []);
        // A reset that is not finished.
        d.pair(1).unwrap();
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
        d.pair(n).unwrap();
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
