//! Settings through an update with the slots of `auris-boot`: point 10 of the power cuts in
//! the PRD, and the way back to the old firmware.

mod sim;

use auris_boot::{Flash, ImageRecord, Layout as Slots, Reason, Slot, choose, confirm, select};
use auris_storage::*;
use sha2::{Digest, Sha256};
use sim::*;

/// The slots are behind the small region of [`SMALL`].
const SLOTS: Slots = Slots {
    selection: [0x2000, 0x2200],
    slots: [0x2400, 0x2C00],
    slot_size: 0x800,
    sector_size: SECTOR as u32,
    target: 7,
};

// The old firmware keeps a level from 0 to 9 as text. The new one keeps percent in one byte,
// and a language beside it.
const V1: Owner = Owner::new(1, 1);
const V2: Owner = Owner::new(1, 2);
const LEVEL: Key = Key::setting(V1, 1, 1);
const PERCENT: Key = Key::setting(V2, 1, 1);
const LANGUAGE: Key = Key::setting(V2, 2, 2);
/// Belongs to a part of the system that the update does not change.
const EPOCH: Key = Key::setting(Owner::new(9, 1), 1, 4);

fn write_image(f: &mut Sim, slot: Slot, version: u16) {
    let body = [version as u8; 64];
    f.erase_sector(SLOTS.slot(slot)).unwrap();
    f.erase_sector(SLOTS.image_record(slot)).unwrap();
    f.program(SLOTS.slot(slot), &body).unwrap();
    let record = ImageRecord {
        target: 7,
        length: 64,
        version: [0, version, 0],
        sha256: Sha256::digest(body).into(),
    };
    f.program(SLOTS.image_record(slot), &record.to_bytes())
        .unwrap();
}

/// Old firmware in slot A with its settings, and new firmware selected in slot B.
fn updated() -> Sim {
    let mut f = Sim::new(0x3400, SECTOR);
    write_image(&mut f, Slot::A, 1);
    select(&mut f, &SLOTS, Slot::A).unwrap();
    choose(&mut f, &SLOTS).unwrap();
    confirm(&mut f, &SLOTS, Slot::A).unwrap();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &LEVEL, b"7").unwrap();
    s.set(&mut f, &EPOCH, &[4; 4]).unwrap();
    write_image(&mut f, Slot::B, 2);
    select(&mut f, &SLOTS, Slot::B).unwrap();
    f
}

fn get(s: &Storage, f: &mut Sim, key: &Key) -> Result<Option<Vec<u8>>, Error<PowerCut>> {
    let mut buf = [0; 4];
    Ok(s.get(f, key, &mut buf)?.map(<[u8]>::to_vec))
}

/// What the new firmware does at each start once it is confirmed.
fn migrate(f: &mut Sim) -> Result<Storage, Error<PowerCut>> {
    let mut s = Storage::open(f, &SMALL)?;
    s.migrate(f, Kind::Setting, V1, V2, |m| {
        let mut level = [0; 1];
        if let Some(&[digit]) = m.get(&LEVEL, &mut level)? {
            m.set(&PERCENT, &[(digit - b'0') * 10])?;
        }
        m.set(&LANGUAGE, b"en")
    })?;
    Ok(s)
}

#[test]
fn a_failed_update_finds_its_settings_again() {
    let mut f = updated();
    assert_eq!(choose(&mut f, &SLOTS).unwrap().reason, Reason::Trial);
    // On trial, the new firmware cannot use its own format, but the old one, also to write.
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &PERCENT), Err(Error::OtherVersion(1)));
    assert_eq!(s.set(&mut f, &PERCENT, &[70]), Err(Error::OtherVersion(1)));
    assert_eq!(s.remove(&mut f, &PERCENT), Err(Error::OtherVersion(1)));
    assert_eq!(get(&s, &mut f, &LEVEL), Ok(Some(b"7".to_vec())));
    s.set(&mut f, &LEVEL, b"8").unwrap();

    // It does not confirm.
    let back = choose(&mut f, &SLOTS).unwrap();
    assert_eq!((back.slot, back.reason), (Slot::A, Reason::Confirmed));
    let s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &LEVEL), Ok(Some(b"8".to_vec())));
}

#[test]
fn point_10_a_cut_during_the_migration() {
    let mut f = updated();
    choose(&mut f, &SLOTS).unwrap();
    confirm(&mut f, &SLOTS, Slot::B).unwrap();
    let mut whole = f.clone();
    whole.operations = 0;
    migrate(&mut whole).unwrap();
    assert!(whole.operations > 10);

    let (mut old, mut new) = (0, 0);
    for at in 0..whole.operations {
        for damage in [
            Damage::Nothing,
            Damage::Half,
            Damage::Scrambled(at as u64),
            Damage::All,
        ] {
            let mut f = f.clone();
            f.left = Some((at, damage));
            assert!(migrate(&mut f).is_err());
            f.left = None;
            let choice = choose(&mut f, &SLOTS).unwrap();
            assert_eq!((choice.slot, choice.reason), (Slot::B, Reason::Confirmed));
            let s = Storage::open(&mut f, &SMALL).unwrap();
            match s.version(&mut f, Kind::Setting, 1).unwrap() {
                Some(1) => {
                    old += 1;
                    assert_eq!(get(&s, &mut f, &LEVEL), Ok(Some(b"7".to_vec())));
                }
                Some(2) => new += 1,
                other => panic!("{other:?}"),
            }
            // The next start finishes it, and one after that changes nothing.
            migrate(&mut f).unwrap();
            let before = f.data.clone();
            let s = migrate(&mut f).unwrap();
            assert_eq!(f.data, before);
            assert_eq!(get(&s, &mut f, &PERCENT), Ok(Some(vec![70])));
            assert_eq!(get(&s, &mut f, &LANGUAGE), Ok(Some(b"en".to_vec())));
            assert_eq!(get(&s, &mut f, &EPOCH), Ok(Some(vec![4; 4])));
        }
    }
    assert!(old > 0 && new > 0);
}

/// The new firmware is confirmed and has migrated, and then its image goes bad. The old one
/// cannot understand the values. It is told so, instead of reading them wrong.
#[test]
fn old_firmware_never_misreads_new_values() {
    let mut f = updated();
    choose(&mut f, &SLOTS).unwrap();
    confirm(&mut f, &SLOTS, Slot::B).unwrap();
    migrate(&mut f).unwrap();
    f.data[SLOTS.slot(Slot::B) as usize] ^= 1;
    assert_eq!(choose(&mut f, &SLOTS).unwrap().slot, Slot::A);
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &LEVEL), Err(Error::OtherVersion(2)));
    assert_eq!(s.set(&mut f, &LEVEL, b"1"), Err(Error::OtherVersion(2)));
    assert_eq!(get(&s, &mut f, &EPOCH), Ok(Some(vec![4; 4])));
    // It may start again from nothing, if it decides to.
    s.clear_owner(&mut f, Kind::Setting, 1).unwrap();
    s.set(&mut f, &LEVEL, b"1").unwrap();
    assert_eq!(get(&s, &mut f, &LEVEL), Ok(Some(b"1".to_vec())));
}
