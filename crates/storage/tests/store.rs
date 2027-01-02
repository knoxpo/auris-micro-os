//! Rules of the store without power cuts: limits, damage, wear, versions.

mod sim;

use auris_boot::Region;
use auris_chip_esp32::layout;
use auris_storage::*;
use sim::*;

const APP: Owner = Owner::new(1, 1);
const APP_2: Owner = Owner::new(1, 2);
const RADIO: Owner = Owner::new(2, 1);
const NAME: Key = Key::setting(APP, 1, 32);
const VOLUME: Key = Key::setting(APP, 2, 4);
const PEER: Key = Key::pairing(RADIO, 1, 32);

const ESP32: Layout = Layout::new(layout::MICRO.settings, 0x1000);

fn esp32() -> Sim {
    Sim::new(0x20_0000, 0x1000)
}

fn get(storage: &Storage, f: &mut Sim, key: &Key) -> Result<Option<Vec<u8>>, Error<PowerCut>> {
    let mut buf = [0; MAX_VALUE];
    Ok(storage.get(f, key, &mut buf)?.map(<[u8]>::to_vec))
}

#[test]
fn values_survive_a_restart() {
    let mut f = esp32();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    assert!(s.was_empty(Kind::Setting) && s.was_empty(Kind::Pairing));
    assert_eq!(get(&s, &mut f, &NAME), Ok(None));
    s.set(&mut f, &NAME, b"first").unwrap();
    s.set(&mut f, &NAME, b"second").unwrap();
    s.set(&mut f, &VOLUME, &[]).unwrap();
    s.set(&mut f, &PEER, b"secret").unwrap();

    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    assert!(!s.was_empty(Kind::Setting) && !s.was_empty(Kind::Pairing));
    assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"second".to_vec())));
    assert_eq!(get(&s, &mut f, &VOLUME), Ok(Some(vec![])));
    assert_eq!(get(&s, &mut f, &PEER), Ok(Some(b"secret".to_vec())));

    s.remove(&mut f, &NAME).unwrap();
    s.remove(&mut f, &NAME).unwrap();
    let s = Storage::open(&mut f, &ESP32).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(None));
}

#[test]
fn limits_are_kept() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(s.set(&mut f, &VOLUME, &[0; 5]), Err(Error::TooLong));
    s.set(&mut f, &VOLUME, &[1; 4]).unwrap();
    assert_eq!(
        s.get(&mut f, &VOLUME, &mut [0; 3]),
        Err(Error::BufferTooSmall)
    );

    // The same number in another owner or kind is another key.
    let other_owner = Key::setting(RADIO, 2, 4);
    let other_kind = Key::pairing(APP, 2, 4);
    s.set(&mut f, &other_owner, &[2; 4]).unwrap();
    s.set(&mut f, &other_kind, &[3; 4]).unwrap();
    assert_eq!(get(&s, &mut f, &VOLUME), Ok(Some(vec![1; 4])));
    s.clear_owner(&mut f, Kind::Setting, APP.id).unwrap();
    assert_eq!(get(&s, &mut f, &VOLUME), Ok(None));
    assert_eq!(get(&s, &mut f, &other_owner), Ok(Some(vec![2; 4])));
    assert_eq!(get(&s, &mut f, &other_kind), Ok(Some(vec![3; 4])));
}

#[test]
fn the_same_value_writes_nothing() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"same").unwrap();
    let before = f.operations;
    s.set(&mut f, &NAME, b"same").unwrap();
    assert_eq!(f.operations, before);
}

#[test]
fn a_full_store_says_so_and_touches_nothing() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    let key = |id| Key::setting(APP, id, 256);
    let stored = (0..)
        .take_while(|&id| match s.set(&mut f, &key(id), &[id as u8; 100]) {
            Ok(()) => true,
            Err(Error::Full) => false,
            Err(e) => panic!("{e:?}"),
        })
        .count() as u16;
    // Three quarters of 976 bytes, less 32 for the version, with 128 for each.
    assert_eq!(stored, 5);
    let before = (f.data.clone(), f.operations);
    for _ in 0..10 {
        assert_eq!(s.set(&mut f, &key(99), &[0; 100]), Err(Error::Full));
        assert_eq!(s.set(&mut f, &key(0), &[0; 256]), Err(Error::Full));
    }
    assert_eq!((f.data.clone(), f.operations), before);
    // What is there can still change, and can be removed.
    for n in 0..20 {
        s.set(&mut f, &key(0), &[n; 100]).unwrap();
    }
    s.remove(&mut f, &key(0)).unwrap();
    s.set(&mut f, &key(99), &[0; 100]).unwrap();
    let s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &key(0)), Ok(None));
    for id in 1..stored {
        assert_eq!(get(&s, &mut f, &key(id)), Ok(Some(vec![id as u8; 100])));
    }
}

#[test]
fn there_is_a_limit_of_keys() {
    let mut f = esp32();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    // One is for the version.
    let count = MAX_KEYS as u16 - 1;
    for id in 0..count {
        s.set(&mut f, &Key::setting(APP, id, 4), &[id as u8])
            .unwrap();
    }
    let one_more = Key::setting(APP, count, 4);
    assert_eq!(s.set(&mut f, &one_more, &[0]), Err(Error::TooManyKeys));
    s.set(&mut f, &Key::setting(APP, 0, 4), &[200]).unwrap();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    s.remove(&mut f, &Key::setting(APP, 7, 4)).unwrap();
    s.set(&mut f, &one_more, &[0]).unwrap();
}

/// Removing many keys leaves records behind that also need room.
#[test]
fn removed_values_stay_removed_and_there_is_always_room_to_remove() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"gone").unwrap();
    s.remove(&mut f, &NAME).unwrap();
    for n in 0..200u32 {
        s.set(&mut f, &VOLUME, &n.to_le_bytes()).unwrap();
        let mut again = Storage::open(&mut f, &SMALL).unwrap();
        assert_eq!(get(&again, &mut f, &NAME), Ok(None));
        // At each place in the bank, up to the very end.
        let mut copy = f.clone();
        again.remove(&mut copy, &VOLUME).unwrap();
        let again = Storage::open(&mut copy, &SMALL).unwrap();
        assert_eq!(get(&again, &mut copy, &VOLUME), Ok(None));
    }
}

#[test]
fn an_erased_setting_leaves_nothing_in_flash() {
    let mut f = esp32();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    s.set(&mut f, &NAME, b"secret").unwrap();
    s.set(&mut f, &VOLUME, &[1; 4]).unwrap();
    let found = |f: &Sim| f.data.windows(6).any(|w| w == b"secret");
    s.remove(&mut f, &NAME).unwrap();
    assert!(found(&f));
    // Also if it is removed already.
    s.erase(&mut f, &NAME).unwrap();
    assert!(!found(&f));
    s.set(&mut f, &NAME, b"secret").unwrap();
    s.erase(&mut f, &NAME).unwrap();
    assert!(!found(&f));
    let s = Storage::open(&mut f, &ESP32).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(None));
    assert_eq!(get(&s, &mut f, &VOLUME), Ok(Some(vec![1; 4])));
}

#[test]
fn clearing_erases_pairing_keys_and_leaves_settings() {
    let mut f = esp32();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    s.set(&mut f, &NAME, b"stays").unwrap();
    s.set(&mut f, &PEER, b"the first secret").unwrap();
    s.set(&mut f, &PEER, b"the second secret").unwrap();
    let found = |f: &Sim, what: &[u8]| f.data.windows(what.len()).any(|w| w == what);
    assert!(!found(&f, b"the first secret") && found(&f, b"the second secret"));
    let settings = f.data[0x1E_0000..0x1E_C000].to_vec();
    s.clear(&mut f, Kind::Pairing).unwrap();
    assert!(!found(&f, b"secret"));
    assert_eq!(settings, &f.data[0x1E_0000..0x1E_C000]);
    assert_eq!(get(&s, &mut f, &PEER), Ok(None));

    s.set(&mut f, &PEER, b"the third secret").unwrap();
    s.clear(&mut f, Kind::Setting).unwrap();
    let s = Storage::open(&mut f, &ESP32).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(None));
    assert_eq!(get(&s, &mut f, &PEER), Ok(Some(b"the third secret".into())));
}

#[test]
fn all_sectors_of_an_area_wear_the_same() {
    let mut f = esp32();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    for n in 0..20_000u32 {
        s.set(&mut f, &VOLUME, &n.to_le_bytes()).unwrap();
        if n % 10 == 0 {
            s.set(&mut f, &PEER, &n.to_le_bytes()).unwrap();
        }
    }
    let settings = &f.erases[0x1E0..0x1EC];
    let pairing = &f.erases[0x1EC..0x1F0];
    let spread = |e: &[u32]| e.iter().max().unwrap() - e.iter().min().unwrap();
    assert!(spread(settings) <= 1 && spread(pairing) <= 1);
    // One erase of each sector for about 1500 small changes.
    assert!((13..=15).contains(&settings[0]), "{settings:?}");
    assert_eq!(f.erases.iter().sum::<u32>(), {
        settings.iter().sum::<u32>() + pairing.iter().sum::<u32>()
    });
}

/// Turns every bit of the bank in use, one at a time. A wrong value never comes out as a good
/// one: it is right, or an error, or the store says that something was lost.
#[test]
fn every_wrong_bit_is_harmless_or_noticed() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"older").unwrap();
    s.set(&mut f, &NAME, b"newer").unwrap();
    s.set(&mut f, &VOLUME, &[5]).unwrap();
    s.set(&mut f, &VOLUME, &[6]).unwrap();
    let (mut errors, mut lost, mut harmless) = (0, 0, 0);
    let end = f.data[..START + 2 * SECTOR]
        .iter()
        .rposition(|&b| b != 0xFF)
        .unwrap();
    for bit in START * 8..(end + 16) * 8 {
        let mut f = f.clone();
        f.data[bit / 8] ^= 1 << (bit % 8);
        let s = Storage::open(&mut f, &SMALL).unwrap();
        let right = |value| Ok(Some(value));
        let name = get(&s, &mut f, &NAME);
        let volume = get(&s, &mut f, &VOLUME);
        assert!(!s.was_empty(Kind::Setting), "bit {bit}");
        if s.was_damaged(Kind::Setting) {
            lost += 1;
            continue;
        }
        assert!(
            name == right(b"newer".to_vec()) || name == Err(Error::Damaged),
            "bit {bit}: {name:?}"
        );
        assert!(
            volume == right(vec![6]) || volume == Err(Error::Damaged),
            "bit {bit}: {volume:?}"
        );
        if name.is_err() || volume.is_err() {
            errors += 1;
        } else {
            harmless += 1;
        }
    }
    println!("{errors} errors, {lost} lost, {harmless} harmless");
    assert!(errors > 0 && lost > 0 && harmless > 0);
}

#[test]
fn a_damaged_value_stays_an_error_until_it_is_replaced() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"good value").unwrap();
    let at = f.data.windows(10).position(|w| w == b"good value").unwrap();
    f.data[at] ^= 4;
    assert_eq!(get(&s, &mut f, &NAME), Err(Error::Damaged));
    // A rewrite must not make it look good again.
    let before = f.erases[START / SECTOR];
    for n in 0..100u32 {
        s.set(&mut f, &VOLUME, &n.to_le_bytes()).unwrap();
    }
    assert!(f.erases[START / SECTOR] > before);
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Err(Error::Damaged));
    s.set(&mut f, &NAME, b"new").unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"new".to_vec())));
}

/// A value holds a copy of a real record. After damage to the record around it, the search for
/// the next record goes through it.
#[test]
fn a_record_inside_a_value_is_not_taken_for_one() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &VOLUME, &[1]).unwrap();
    let forged = f.data[START + 80..START + 112].to_vec();
    s.set(&mut f, &VOLUME, &[2]).unwrap();
    let long = Key::setting(APP, 3, 64);
    s.set(&mut f, &long, &forged).unwrap();
    let copies = f.data.windows(32).filter(|w| *w == forged).count();
    assert_eq!(copies, 2, "the first one is the original");
    let at = f.data.windows(32).rposition(|w| w == forged).unwrap() - 16;
    f.data[at + 14] ^= 0xFF;
    let s = Storage::open(&mut f, &SMALL).unwrap();
    assert!(s.was_damaged(Kind::Setting));
    assert_eq!(get(&s, &mut f, &VOLUME), Ok(Some(vec![2])));
}

/// A cell that cannot be cleared or erased any more is an error and never a wrong value.
#[test]
fn worn_out_cells_are_noticed() {
    let mut noticed = 0;
    for at in START..START + 4 * SECTOR {
        let mut f = Sim::small();
        let mut s = Storage::open(&mut f, &SMALL).unwrap();
        f.stuck = Some((at, 0x10));
        let mut last = None;
        for n in 0..40u8 {
            match s.set(&mut f, &NAME, &[n; 20]) {
                Ok(()) => last = Some(vec![n; 20]),
                Err(Error::NotKept) => {
                    noticed += 1;
                    let now = get(&s, &mut f, &NAME);
                    assert!(now == Ok(last.clone()) || now == Ok(Some(vec![n; 20])));
                    break;
                }
                Err(e) => panic!("{e:?}"),
            }
            assert_eq!(get(&s, &mut f, &NAME), Ok(last.clone()));
        }
    }
    // The others are cells that hold a one anyway, or were not used yet.
    println!("{noticed} noticed");
    assert!(noticed > 500);
}

#[test]
fn a_secret_that_cannot_be_erased_is_an_error() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &PEER, &[0; 32]).unwrap();
    let at = f.data[PAIRING].windows(32).position(|w| w == [0; 32]);
    f.stuck = Some((PAIRING.start + at.unwrap(), 1));
    assert_eq!(s.clear(&mut f, Kind::Pairing), Err(Error::NotKept));
}

/// The flash reports one error, although it did what it should, and the program goes on.
#[test]
fn an_error_of_the_flash_does_not_bring_old_values_back() {
    for kind in [Kind::Setting, Kind::Pairing] {
        let [key, other] = [1, 2].map(|id| match kind {
            Kind::Setting => Key::setting(APP, id, 200),
            Kind::Pairing => Key::pairing(APP, id, 200),
        });
        let mut failed = 0;
        // Enough changes for some rewrites of the settings.
        for at in 0..120 {
            let mut f = Sim::small();
            let mut s = Storage::open(&mut f, &SMALL).unwrap();
            s.set(&mut f, &other, b"other").unwrap();
            f.fail_once = Some(at);
            for n in 0..30 {
                let result = s.set(&mut f, &key, &[n; 90]);
                failed += usize::from(result == Err(Error::Flash(PowerCut)));
                if result.is_err() {
                    s.set(&mut f, &key, &[n; 90]).unwrap();
                }
                let mut copy = f.clone();
                let again = Storage::open(&mut copy, &SMALL).unwrap();
                for (s, f) in [(&s, &mut f), (&again, &mut copy)] {
                    assert_eq!(get(s, f, &key), Ok(Some(vec![n; 90])));
                    assert_eq!(get(s, f, &other), Ok(Some(b"other".to_vec())));
                }
            }
        }
        assert_eq!(failed, 120, "each one showed once");
    }
}

/// A rewrite fails at any point, and the next change goes on in the old bank.
#[test]
fn what_follows_a_failed_rewrite_is_kept() {
    let mut start = Sim::small();
    let mut s = Storage::open(&mut start, &SMALL).unwrap();
    s.set(&mut start, &VOLUME, &[1]).unwrap();
    for at in 0.. {
        let mut f = start.clone();
        let mut s = Storage::open(&mut f, &SMALL).unwrap();
        f.fail_once = Some(at);
        let done = s.clear_owner(&mut f, Kind::Setting, 99).is_ok();
        f.fail_once = None;
        s.set(&mut f, &VOLUME, &[2]).unwrap();
        let s = Storage::open(&mut f, &SMALL).unwrap();
        assert_eq!(get(&s, &mut f, &VOLUME), Ok(Some(vec![2])), "{at}");
        if done {
            assert!(at > 9);
            break;
        }
    }
}

/// A call fails although flash did what it should. When the next call then says that it worked,
/// a restart must find what that one left, and no pairing key that it replaced or removed.
#[test]
fn success_after_an_error_holds_after_a_restart() {
    type Call<'a> = &'a dyn Fn(&mut Storage, &mut Sim) -> Result<(), Error<PowerCut>>;
    let (first, second) = ([0x11; 100], [0x22; 100]);
    for kind in [Kind::Setting, Kind::Pairing] {
        let key = |owner, id| match kind {
            Kind::Setting => Key::setting(owner, id, 200),
            Kind::Pairing => Key::pairing(owner, id, 200),
        };
        let [value, other, new_value] = [key(APP, 1), key(APP, 2), key(APP_2, 1)];
        let store_first: Call = &|s, f| s.set(f, &value, &first);
        let store_second: Call = &|s, f| s.set(f, &value, &second);
        let remove: Call = &|s, f| s.remove(f, &value);
        let migrate: Call = &|s, f| {
            s.migrate(f, kind, APP, APP_2, |m| {
                m.set(&new_value, &second)?;
                m.set(&key(APP_2, 2), b"other")
            })
        };
        // The last part says what is there after the second call.
        let cases = [
            (true, store_second, store_first, Some(first)),
            (true, store_second, remove, None),
            (true, remove, store_first, Some(first)),
            (true, remove, remove, None),
            (false, store_second, remove, None),
            (true, migrate, migrate, Some(second)),
        ];
        for (n, (stored, fails, then, left)) in cases.into_iter().enumerate() {
            for fail_more in 0..3 {
                for at in 0..100 {
                    let mut f = Sim::small();
                    let mut s = Storage::open(&mut f, &SMALL).unwrap();
                    s.set(&mut f, &other, b"other").unwrap();
                    if stored {
                        store_first(&mut s, &mut f).unwrap();
                    }
                    (f.fail_once, f.fail_more) = (Some(at), fail_more);
                    if fails(&mut s, &mut f).is_ok() {
                        assert!(at > 1);
                        break;
                    }
                    if then(&mut s, &mut f).is_err() {
                        continue;
                    }
                    let what = format!("{kind:?}, case {n}, error {at} and {fail_more} more");
                    if kind == Kind::Pairing {
                        for old in [first, second] {
                            let found = f.data.windows(100).any(|w| w == old);
                            assert_eq!(found, left == Some(old), "{what}");
                        }
                    }
                    let s = Storage::open(&mut f, &SMALL).unwrap();
                    let owner = if n == 5 { APP_2 } else { APP };
                    let left = left.map(|v| v.to_vec());
                    assert_eq!(get(&s, &mut f, &key(owner, 1)), Ok(left), "{what}");
                    let other = get(&s, &mut f, &key(owner, 2));
                    assert_eq!(other, Ok(Some(b"other".to_vec())), "{what}");
                }
            }
        }
    }
}

/// One wrong bit brings a removed value back when the list of keys is full.
#[test]
fn a_full_list_and_a_wrong_bit_do_not_lock_the_store() {
    let mut f = esp32();
    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    let key = |id| Key::setting(APP, id, 4);
    let count = MAX_KEYS as u16 - 1;
    for id in 0..count {
        s.set(&mut f, &key(id), &[id as u8]).unwrap();
    }
    s.remove(&mut f, &key(7)).unwrap();
    // Behind the header, and 32 bytes for each value and the version.
    let removed = 0x1E_0000 + 48 + 32 * MAX_KEYS;
    s.set(&mut f, &key(count), &[99]).unwrap();
    f.data[removed + 12] ^= 1;

    let mut s = Storage::open(&mut f, &ESP32).unwrap();
    assert!(s.was_damaged(Kind::Setting));
    for id in 0..count {
        assert_eq!(get(&s, &mut f, &key(id)), Ok(Some(vec![id as u8])));
    }
    assert_eq!(get(&s, &mut f, &key(count)), Ok(Some(vec![99])));
    s.set(&mut f, &key(0), &[100]).unwrap();
    assert_eq!(s.set(&mut f, &key(200), &[0]), Err(Error::TooManyKeys));
    s.remove(&mut f, &key(7)).unwrap();
    s.remove(&mut f, &key(8)).unwrap();
    s.set(&mut f, &key(200), &[0]).unwrap();
}

/// Changes both copies of what makes a bank valid, with the right CRC.
fn change_header(f: &mut Sim, bank: usize, change: impl Fn(&mut [u8])) {
    for header in f.data[bank + 16..bank + 48].chunks_mut(16) {
        change(header);
        let crc = auris_boot::crc32(&header[..12]);
        header[12..].copy_from_slice(&crc.to_le_bytes());
    }
}

#[test]
fn another_format_is_left_alone() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"mine").unwrap();
    change_header(&mut f, START, |header| header[4] = 2);
    let before = f.data.clone();
    assert!(matches!(
        Storage::open(&mut f, &SMALL),
        Err(Error::OtherFormat)
    ));
    assert_eq!(f.data, before);
}

#[test]
fn the_number_of_a_bank_may_wrap() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    // An empty bank with the last number there is.
    s.clear(&mut f, Kind::Setting).unwrap();
    change_header(&mut f, START + 2 * SECTOR, |header| {
        header[8..12].fill(0xFF)
    });
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert!(!s.was_empty(Kind::Setting));
    s.set(&mut f, &NAME, b"old").unwrap();

    // Cut after the new bank became valid, before the old one was erased.
    let mut whole = f.clone();
    whole.operations = 0;
    s.clear(&mut whole, Kind::Setting).unwrap();
    let erases_and_mark = 3;
    f.left = Some((whole.operations - erases_and_mark, Damage::Nothing));
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert!(s.clear(&mut f, Kind::Setting).is_err());
    f.left = None;
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(None));
    s.set(&mut f, &NAME, b"new").unwrap();
    let s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"new".to_vec())));
}

#[test]
fn a_migration_that_fails_changes_nothing() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"name").unwrap();
    let new_name = Key::setting(APP_2, 1, 32);
    let failed = s.migrate(&mut f, Kind::Setting, APP, APP_2, |m| {
        m.set(&new_name, b"half done")?;
        // The new firmware cannot store with an old key, nor the other way round.
        assert_eq!(m.set(&NAME, b"x"), Err(Error::OtherVersion(2)));
        assert_eq!(
            m.get(&new_name, &mut [0; 32]).map(|_| ()),
            Err(Error::OtherVersion(1))
        );
        m.set(&new_name, &[0; 33])
    });
    assert_eq!(failed, Err(Error::TooLong));
    for _ in 0..2 {
        assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"name".to_vec())));
        s = Storage::open(&mut f, &SMALL).unwrap();
    }
    // A version in between was skipped.
    let third = Owner::new(1, 3);
    let skipped = s.migrate(&mut f, Kind::Setting, APP_2, third, |_| Ok(()));
    assert_eq!(skipped, Err(Error::OtherVersion(1)));
}

/// Devices in the field have their values there. Another split would lose them.
#[test]
fn each_profile_splits_its_settings_as_documented() {
    for (profile, wanted) in [
        (
            layout::MICRO,
            Layout {
                settings: Area::new(0x1E_0000, 12, 0x1000),
                pairing: Some(Area::new(0x1E_C000, 4, 0x1000)),
            },
        ),
        (
            layout::LITE_1M,
            Layout {
                settings: Area::new(0xF_0000, 6, 0x1000),
                pairing: Some(Area::new(0xF_6000, 2, 0x1000)),
            },
        ),
        (
            layout::LITE_512K,
            Layout {
                settings: Area::new(0x7_0000, 6, 0x1000),
                pairing: Some(Area::new(0x7_6000, 2, 0x1000)),
            },
        ),
        (
            layout::NANO,
            Layout {
                settings: Area::new(0xA000, 2, 0x1000),
                pairing: None,
            },
        ),
    ] {
        let layout = Layout::new(profile.settings, profile.boot.sector_size);
        assert_eq!(layout, wanted, "{}", profile.name);
    }
}

/// Four sectors could only be split into banks of one and of a half.
#[test]
#[should_panic(expected = "settings take 2, 8 or 16 sectors")]
fn another_number_of_sectors_is_refused() {
    Layout::new(Region::new(0x1000, 0x5000), 0x1000);
}

#[test]
fn without_a_place_for_pairing_keys_only_settings_work() {
    let nano = layout::NANO;
    let layout = Layout::new(nano.settings, nano.boot.sector_size);
    let mut f = Sim::around(nano.settings, 0x1000);
    let mut s = Storage::open(&mut f, &layout).unwrap();
    s.set(&mut f, &NAME, b"kitchen").unwrap();
    let before = f.operations;
    let refused = Err(Error::NoPairing);
    assert_eq!(s.set(&mut f, &PEER, b"secret"), refused);
    assert_eq!(s.remove(&mut f, &PEER), refused);
    assert_eq!(s.clear(&mut f, Kind::Pairing), refused);
    assert_eq!(s.clear_owner(&mut f, Kind::Pairing, RADIO.id), refused);
    let next = Owner::new(RADIO.id, 2);
    let moved = s.migrate(&mut f, Kind::Pairing, RADIO, next, |_| Ok(()));
    assert_eq!(moved, refused);
    assert_eq!(get(&s, &mut f, &PEER), Err(Error::NoPairing));
    let version = s.version(&mut f, Kind::Pairing, RADIO.id);
    assert_eq!(version, Err(Error::NoPairing));
    assert!(s.was_empty(Kind::Pairing) && !s.was_damaged(Kind::Pairing));
    assert_eq!(f.operations, before);

    let s = Storage::open(&mut f, &layout).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"kitchen".to_vec())));
    assert!(f.neighbours_are_untouched());
}

/// Written by the version before the system got more room: an epoch, and one value of a program.
#[test]
fn a_store_of_the_first_version_is_read_and_goes_on() {
    #[rustfmt::skip]
    const FIRST: [u8; 176] = [
        0x41, 0x55, 0x45, 0x52, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        0x41, 0x55, 0x53, 0x54, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x5C, 0x06, 0x71, 0xD0,
        0x41, 0x55, 0x53, 0x54, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x5C, 0x06, 0x71, 0xD0,
        0x00, 0x00, 0x00, 0x00, 0x4D, 0x00, 0x0C, 0xA6, 0xC4, 0x1E, 0x01, 0xFF, 0xFF, 0xFF, 0x02, 0x00,
        0x01, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        0x00, 0x00, 0x00, 0x00, 0x67, 0x2D, 0xD7, 0xE6, 0xA9, 0x4E, 0x01, 0xFF, 0x01, 0x00, 0x08, 0x00,
        0x01, 0x02, 0x03, 0x04, 0x05, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        0x00, 0x00, 0x00, 0x00, 0x7D, 0x4A, 0x3A, 0x34, 0xB8, 0x66, 0x01, 0x00, 0xFF, 0xFF, 0x02, 0x00,
        0x01, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        0x00, 0x00, 0x00, 0x00, 0x44, 0x3C, 0xC2, 0x00, 0xCA, 0xC2, 0x01, 0x00, 0x01, 0x00, 0x07, 0x00,
        0x6B, 0x69, 0x74, 0x63, 0x68, 0x65, 0x6E, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    ];
    let nano = layout::NANO;
    let layout = Layout::new(nano.settings, 0x1000);
    let mut f = Sim::around(nano.settings, 0x1000);
    f.data[START..][..FIRST.len()].copy_from_slice(&FIRST);
    f.data[START + 0x1000..][..4].copy_from_slice(&FIRST[..4]);
    let epoch = Key::setting(Owner::new(SYSTEM_OWNERS + 1, 1), 1, 8);
    let mut s = Storage::open(&mut f, &layout).unwrap();
    assert_eq!(f.operations, 0);
    for n in 0..300u32 {
        assert!(!s.has_lost(Kind::Setting) && !s.was_empty(Kind::Setting));
        assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"kitchen".to_vec())));
        assert_eq!(
            get(&s, &mut f, &epoch),
            Ok(Some(vec![1, 2, 3, 4, 5, 0, 0, 0]))
        );
        s.set(&mut f, &VOLUME, &n.to_le_bytes()).unwrap();
        s = Storage::open(&mut f, &layout).unwrap();
    }
}

/// A program takes all that it can, and the system still has its room, which can go on changing.
#[test]
fn a_full_program_leaves_the_system_its_room_in_each_profile() {
    for profile in &layout::ALL {
        let layout = Layout::new(profile.settings, 0x1000);
        for (kind, length) in [
            (Kind::Setting, 1),
            (Kind::Setting, 256),
            (Kind::Pairing, 1),
            (Kind::Pairing, 256),
        ] {
            if kind == Kind::Pairing && layout.pairing.is_none() {
                continue;
            }
            let key = |owner, id| match kind {
                Kind::Setting => Key::setting(owner, id, 256),
                Kind::Pairing => Key::pairing(owner, id, 256),
            };
            let system = Owner::new(SYSTEM_OWNERS + 2, 1);
            let mut f = Sim::around(profile.settings, 0x1000);
            let mut s = Storage::open(&mut f, &layout).unwrap();
            let full = (0..)
                .take_while(|&id| s.set(&mut f, &key(APP, id), &[7; 256][..length]).is_ok())
                .count() as u16;
            for n in 0..60 {
                for id in 0..4 {
                    s.set(&mut f, &key(system, id), &[n; 96]).unwrap();
                }
                s.set(&mut f, &key(APP, 0), &[n; 256][..length]).unwrap();
            }
            // Not more than its own part.
            assert_eq!(
                s.set(&mut f, &key(system, 9), &[0; 96]),
                Err(Error::Full),
                "{} {kind:?}",
                profile.name
            );
            let s = Storage::open(&mut f, &layout).unwrap();
            for id in 0..4 {
                assert_eq!(get(&s, &mut f, &key(system, id)), Ok(Some(vec![59; 96])));
            }
            for id in 1..full {
                assert_eq!(get(&s, &mut f, &key(APP, id)), Ok(Some(vec![7; length])));
            }
            assert!(f.neighbours_are_untouched());
        }
    }
}

/// Without this, the first rewrite would forget that a value had gone.
#[test]
fn a_loss_is_remembered_until_everything_is_cleared() {
    let mut f = Sim::small();
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    s.set(&mut f, &NAME, b"older").unwrap();
    s.set(&mut f, &NAME, b"newer").unwrap();
    assert!(!s.has_lost(Kind::Setting));
    let at = f.data.windows(5).position(|w| w == b"newer").unwrap();
    f.data[at - 4] ^= 1;
    let mut s = Storage::open(&mut f, &SMALL).unwrap();
    assert_eq!(get(&s, &mut f, &NAME), Ok(Some(b"older".to_vec())));
    for n in 0..100u32 {
        assert!(s.has_lost(Kind::Setting) && !s.has_lost(Kind::Pairing));
        s.set(&mut f, &VOLUME, &n.to_le_bytes()).unwrap();
        s = Storage::open(&mut f, &SMALL).unwrap();
    }
    assert!(!s.was_damaged(Kind::Setting));
    s.clear_owner(&mut f, Kind::Setting, APP.id).unwrap();
    assert!(
        Storage::open(&mut f, &SMALL)
            .unwrap()
            .has_lost(Kind::Setting)
    );
    s.clear(&mut f, Kind::Setting).unwrap();
    assert!(!s.has_lost(Kind::Setting));
    assert!(
        !Storage::open(&mut f, &SMALL)
            .unwrap()
            .has_lost(Kind::Setting)
    );
}
