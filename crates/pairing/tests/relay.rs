//! Somebody sits between a phone and the device while the phone pairs. He has paired over Bluetooth with both,
//! and passes the proof on. This shows what that gives him later. It is a known weakness and not a rule that somebody
//! wants: "Known weaknesses" in proposals/connect-pairing.md.

mod common;

use auris_pairing::*;
use common::{Device, app, devices, id};

/// The Bluetooth keys of the relay with the device.
const RELAY: [u8; 40] = [0xEE; 40];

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

/// The proof cannot cover the Bluetooth keys, because no app can see them. So the device stores those of the relay.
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

/// Without a relay, the label code alone never takes the place of the owner.
#[test]
fn somebody_who_only_has_the_label_code_becomes_a_user() {
    for mut d in devices() {
        assert_eq!(pair(&mut d, None, 1, &[1; 40]), Ok(Role::Owner));
        let nobody = known(&mut d, &RELAY);
        assert_eq!(nobody, None);
        assert_eq!(pair(&mut d, nobody, 2, &RELAY), Ok(Role::User));
        assert_eq!(all(&mut d), [(id(1), Role::Owner), (id(2), Role::User)]);
    }
}
