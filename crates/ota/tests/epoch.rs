//! The security epoch in the settings, with power cuts at every write and erase from the first
//! start of a new version to the raised epoch.

mod common;

use auris_boot::{Flash, Reason, Slot};
use auris_chip_esp32::SETTINGS;
use auris_ota::{
    Device, Error, NotReady, Refusal,
    epoch::{self, Ambiguous, Epoch, Lowest},
};
use auris_storage::{
    Error as StorageError, Key, Kind, MAX_VALUE, Owner, Storage,
    typed::{AnySetting, Setting, Text},
};
use common::*;

const LAMP: &str = "lamp";
const APP: Key = Key::setting(Owner::new(1, 1), 1, 4);
/// The epoch of version 1 is 2, and that of version 2 is 3.
const fn epoch_of(version: u16) -> u32 {
    version as u32 + 1
}

fn open(f: &mut Sim) -> Result<Storage, StorageError<PowerCut>> {
    Storage::open(f, &auris_storage::Layout::new(SETTINGS, SECTOR as u32))
}

/// What the program does with the epoch at a start. Returns the lowest epoch that it accepts.
fn raise(f: &mut Sim, running: Slot, version: u16) -> Result<u32, StorageError<PowerCut>> {
    let mut storage = open(f)?;
    let lowest = epoch::raise(&mut storage, f, &LAYOUT, running, LAMP, epoch_of(version))?;
    Ok(lowest.epoch)
}

/// One start of the device: the bootloader, the self-test with its yes, and the epoch.
fn start(f: &mut Sim) -> Result<(u16, u32), StorageError<PowerCut>> {
    let choice = match auris_boot::choose(f, &LAYOUT) {
        Err(auris_boot::Error::Flash(e)) => return Err(e.into()),
        other => other.unwrap(),
    };
    let version = choice.image.version[1];
    let before = raise(f, choice.slot, version)?;
    if choice.reason != Reason::Trial {
        return Ok((version, before));
    }
    assert_eq!(before, epoch_of(1), "raised during the trial");
    match auris_boot::confirm(f, &LAYOUT, choice.slot) {
        Err(auris_boot::Error::Flash(e)) => return Err(e.into()),
        other => other.unwrap(),
    }
    Ok((version, raise(f, choice.slot, version)?))
}

/// Version 1 has run, and version 2 waits for its first start. The settings hold this many values
/// before, so that in some cases the epoch needs a rewrite of them.
fn updated(values: usize) -> Sim {
    let mut f = from_cable();
    let place = SETTINGS.start as usize..SETTINGS.end as usize;
    f.data[place].fill(0xFF);
    let mut storage = open(&mut f).unwrap();
    for n in 0..values {
        let value = (n as u32).to_le_bytes();
        storage.set(&mut f, &APP, &value).unwrap();
    }
    assert_eq!(start(&mut f), Ok((1, epoch_of(1))));
    install(&mut f, Slot::A, &release(2)).unwrap();
    f.log.clear();
    f
}

#[test]
fn the_epoch_goes_up_only_after_the_confirmation() {
    let mut f = updated(1);
    let choice = auris_boot::choose(&mut f, &LAYOUT).unwrap();
    assert_eq!((choice.slot, choice.reason), (Slot::B, Reason::Trial));
    assert_eq!(raise(&mut f, Slot::B, 2), Ok(epoch_of(1)));
    // It did not confirm, so version 1 is back, and its epoch is still good enough.
    assert_eq!(start(&mut f), Ok((1, epoch_of(1))));
    // The next try works.
    install(&mut f, Slot::A, &release(2)).unwrap();
    assert_eq!(start(&mut f), Ok((2, epoch_of(2))));
    assert_eq!(start(&mut f), Ok((2, epoch_of(2))));
}

#[test]
fn a_refused_version_that_starts_for_lack_of_another_raises_nothing() {
    let mut f = updated(0);
    auris_boot::choose(&mut f, &LAYOUT).unwrap();
    assert_eq!(start(&mut f).unwrap().0, 1);
    f.data[LAYOUT.slot(Slot::A) as usize] ^= 1;
    assert_eq!(start(&mut f), Ok((2, epoch_of(1))));
}

#[test]
fn an_older_epoch_is_refused_and_nothing_changes() {
    let mut f = updated(0);
    let (_, lowest) = start(&mut f).unwrap();
    let device = Device {
        epoch: lowest,
        ..device(Slot::B)
    };
    let before = f.data.clone();
    for (epoch, expected) in [
        (lowest - 1, Refusal::OlderEpoch),
        // Reaches the program's own question, so every other check has passed.
        (lowest, Refusal::NotReady(NotReady::Power)),
    ] {
        let manifest = encode(&auris_ota::Manifest {
            epoch,
            ..manifest(3)
        });
        let result = device.begin(
            &mut device.limit(&mut f, || ()),
            &manifest,
            &fake_signature(&manifest),
            |_| Err(NotReady::Power),
        );
        assert_eq!(result.err(), Some(Error::Refused(expected)));
    }
    assert!(f.data == before);
}

/// A program from the cable counts as confirmed, and may be older.
#[test]
fn an_older_program_does_not_lower_it() {
    let mut f = updated(0);
    assert_eq!(start(&mut f), Ok((2, epoch_of(2))));
    let choice = LAYOUT.slot_b.as_ref().unwrap().selection;
    for sector in choice {
        f.erase_sector(sector).unwrap();
    }
    assert_eq!(start(&mut f), Ok((1, epoch_of(2))));
    assert!(auris_boot::is_confirmed(&mut f, &LAYOUT, Slot::A).unwrap());
    let device = Device {
        epoch: raise(&mut f, Slot::A, 1).unwrap(),
        ..device(Slot::A)
    };
    let manifest = encode(&auris_ota::Manifest {
        epoch: epoch_of(1),
        ..manifest(3)
    });
    let result = device.begin(
        &mut device.limit(&mut f, || ()),
        &manifest,
        &fake_signature(&manifest),
        |_| Ok(()),
    );
    assert_eq!(result.err(), Some(Error::Refused(Refusal::OlderEpoch)));
}

/// A device that cannot store the number could take no update, also none that repairs it.
#[test]
fn a_store_that_the_program_has_filled_still_has_room() {
    for length in [1, 256] {
        let mut f = from_cable();
        f.data[SETTINGS.start as usize..SETTINGS.end as usize].fill(0xFF);
        let mut storage = open(&mut f).unwrap();
        let key = |n| Key::setting(Owner::new(1, 1), n, 256);
        let value = [7; 256];
        let count = (0..)
            .take_while(|&n| storage.set(&mut f, &key(n), &value[..length]).is_ok())
            .count() as u16;
        assert!(count > 5);
        assert_eq!(start(&mut f), Ok((1, epoch_of(1))));
        install(&mut f, Slot::A, &release(2)).unwrap();
        assert_eq!(start(&mut f), Ok((2, epoch_of(2))));

        // And the program still has as much room as before.
        let mut storage = open(&mut f).unwrap();
        for _ in 0..200 {
            for fill in [8, 9] {
                let new = [fill; 256];
                storage.set(&mut f, &key(0), &new[..length]).unwrap();
            }
        }
        assert!(storage.set(&mut f, &key(count), &value[..length]).is_err());
        let mut buf = [0; 256];
        for n in 1..count {
            let stored = storage.get(&mut f, &key(n), &mut buf).unwrap().unwrap();
            assert_eq!(stored, &value[..length]);
        }
        assert_eq!(start(&mut f), Ok((2, epoch_of(2))));
    }
}

#[test]
fn a_damaged_epoch_goes_back_to_that_of_the_program() {
    let mut f = updated(0);
    start(&mut f).unwrap();
    let place = SETTINGS.start as usize..SETTINGS.end as usize;
    let good = f.data.clone();
    for at in place {
        // Every place that says 3 or 2, which includes the value.
        if [2, 3].contains(&good[at]) {
            f.data.copy_from_slice(&good);
            f.data[at] ^= 1;
            assert_eq!(start(&mut f), Ok((2, epoch_of(2))), "{at:#x}");
        }
    }
}

/// It may only go down with a message, also if the program that runs is an older one.
#[test]
fn damage_that_loses_the_number_is_reported() {
    let mut f = updated(0);
    assert_eq!(start(&mut f), Ok((2, epoch_of(2))));
    put(&mut f, Slot::A, 1);
    f.data[CHOICE.start as usize..CHOICE.end as usize].fill(0xFF);
    let good = f.data.clone();
    let (mut kept, mut lost) = (0, 0);
    for at in SETTINGS.start as usize..SETTINGS.end as usize {
        for bit in 0..8 {
            if good[at] == 0xFF {
                continue;
            }
            f.data.copy_from_slice(&good);
            f.data[at] ^= 1 << bit;
            let mut storage = open(&mut f).unwrap();
            let own = epoch_of(1) - 1;
            let lowest = epoch::raise(&mut storage, &mut f, &LAYOUT, Slot::A, LAMP, own).unwrap();
            if lowest.epoch == epoch_of(2) {
                kept += 1;
            } else {
                assert!(lowest.lost, "{at:#x} {bit}: {lowest:?}");
                lost += 1;
            }
        }
    }
    assert!(kept > 0 && lost > 0, "{kept} {lost}");
}

#[test]
fn the_number_of_another_product_does_not_count() {
    let mut f = from_cable();
    let mut raise = |product, own| {
        let mut storage = open(&mut f).unwrap();
        epoch::raise(&mut storage, &mut f, &LAYOUT, Slot::A, product, own)
            .unwrap()
            .epoch
    };
    assert_eq!(raise("radio", 5), 5);
    // One that never raised its own leaves the number for the product that did.
    assert_eq!((raise(LAMP, 0), raise("radio", 0)), (0, 5));
    assert_eq!((raise(LAMP, 1), raise(LAMP, 0)), (1, 1));
    assert_eq!(raise("radio", 0), 0);
}

/// A device in recovery keeps its slot choice, which can still name the other slot.
#[test]
fn a_recovered_program_raises_it_too() {
    let mut f = updated(0);
    assert_eq!(start(&mut f), Ok((2, epoch_of(2))));
    f.data[LAYOUT.slot(Slot::B) as usize] ^= 1;
    put(&mut f, Slot::A, 9);
    for _ in 0..2 {
        assert_eq!(start(&mut f), Ok((9, epoch_of(9))));
    }
    put(&mut f, Slot::A, 2);
    assert_eq!(start(&mut f), Ok((2, epoch_of(9))));
}

/// Each erase stops all threads. So no two may come without a pause, also on a new device.
#[test]
fn it_pauses_after_each_erase_and_leaves_the_rest_alone() {
    let mut f = from_cable();
    let before = f.data.clone();
    f.log.clear();
    let mut pauses = 0;
    let mut raise = |f: &mut Sim, own| {
        let pause = || pauses += 1;
        epoch::raise_in(f, SETTINGS, &LAYOUT, Slot::A, LAMP, own, pause).unwrap()
    };
    let lowest = |epoch, lost| Lowest { epoch, lost };
    assert_eq!(raise(&mut f, 3), lowest(3, true));
    let erases = f.log.iter().filter(|op| matches!(op, Op::Erase(_))).count();
    assert_eq!(raise(&mut f, 1), lowest(3, false));
    assert!(erases >= 6 && pauses >= erases, "{pauses} {erases}");
    let settings = SETTINGS.start as usize..SETTINGS.end as usize;
    assert!(f.data[..settings.start] == before[..settings.start]);
    assert!(f.data[settings.end..] == before[settings.end..]);
}

#[test]
fn power_cuts_never_raise_it_too_early_and_never_lose_it() {
    // How many values there is room for before the first rewrite.
    let mut f = updated(0);
    let mut storage = open(&mut f).unwrap();
    let full = (0..)
        .take_while(|n| {
            f.log.clear();
            let value = (*n as u32).to_le_bytes();
            storage.set(&mut f, &APP, &value).unwrap();
            !f.log.iter().any(|op| matches!(op, Op::Erase(_)))
        })
        .count();
    let mut erased = false;
    for values in [0, 1, full - 1, full, full + 1] {
        let begin = updated(values);
        let mut whole = begin.clone();
        assert_eq!(start(&mut whole), Ok((2, epoch_of(2))));
        // The trial, the confirmation and the epoch at least.
        assert!(whole.log.len() >= 3);
        erased |= whole.log.iter().any(|op| matches!(op, Op::Erase(_)));
        for cut in 0..whole.log.len() {
            for damage in DAMAGE {
                let mut f = begin.clone();
                f.left = Some((cut, damage));
                assert_eq!(
                    start(&mut f),
                    Err(StorageError::Flash(PowerCut)),
                    "{cut} {damage:?}"
                );
                f.left = None;
                // A version that comes back is still accepted, and a confirmed one has its epoch.
                let (version, lowest) = start(&mut f).unwrap();
                assert_eq!(lowest, epoch_of(version), "{values} {cut} {damage:?}");
                assert_eq!(start(&mut f), Ok((version, lowest)));
                if values > 0 {
                    let mut buf = [0; 4];
                    let storage = open(&mut f).unwrap();
                    // So `auris::update` prints nothing about it.
                    assert!(
                        !storage.was_damaged(Kind::Setting) && !storage.was_empty(Kind::Setting)
                    );
                    let app = storage.get(&mut f, &APP, &mut buf).unwrap().unwrap();
                    assert_eq!(app, (values as u32 - 1).to_le_bytes());
                }
            }
        }
    }
    assert!(erased, "no case needed a rewrite of the settings");
}

const LEVEL: Setting<u16> = Setting::new("level", 7);
const PLACE: Setting<Text<60>> = Setting::new("place", Text::new("here"));
const LONG: &str = "a text that is long enough to need a rewrite of all soon";

/// What the shell and the update do to the one store that they share.
#[derive(Clone, Copy)]
enum Use {
    /// As the command `set` does it.
    Type(&'static dyn AnySetting, &'static str),
    Unset(&'static dyn AnySetting),
    Raise(u32),
}

/// What is stored: the level, the place and the epoch.
type Kept = (u16, String, u32);

fn kept(storage: &mut Storage, f: &mut Sim) -> Kept {
    let level = LEVEL.get(storage, f).unwrap();
    let place = PLACE.get(storage, f).unwrap();
    let epoch = epoch::raise_if(false, storage, f, LAMP, 0).unwrap().epoch;
    (level, place.as_str().into(), epoch)
}

/// The update and the shell use one store, and the power goes at every write and erase of their work. Each value is
/// the old or the new one, all others stay, and no pairing key changes.
#[test]
fn power_cuts_mix_nothing_while_the_shell_and_the_update_share_the_store() {
    use Use::*;
    let whole = auris_storage::Layout::new(SETTINGS, SECTOR as u32);
    let places = auris_storage::Layout {
        pairing: None,
        ..whole
    };
    let mut begin = from_cable();
    begin.data[SETTINGS.start as usize..SETTINGS.end as usize].fill(0xFF);
    let bond = Key::pairing(Owner::new(1, 1), 1, 32);
    let mut storage = Storage::open(&mut begin, &whole).unwrap();
    storage.set(&mut begin, &bond, &[0x5A; 32]).unwrap();
    // So full that the work below needs a rewrite.
    for n in 0u32.. {
        begin.log.clear();
        let before = begin.clone();
        storage.set(&mut begin, &APP, &n.to_le_bytes()).unwrap();
        if begin.log.iter().any(|op| matches!(op, Op::Erase(_))) {
            begin = before;
            break;
        }
    }
    let app = |f: &mut Sim| {
        let mut buf = [0; 4];
        let storage = Storage::open(f, &places).unwrap();
        storage.get(f, &APP, &mut buf).unwrap().unwrap().to_vec()
    };
    let (app_before, pairing) = (
        app(&mut begin),
        SETTINGS.end as usize - SETTINGS.size() as usize / 4..SETTINGS.end as usize,
    );
    let work = [
        Type(&LEVEL, "300"),
        Raise(3),
        Type(&PLACE, LONG),
        Type(&LEVEL, "301"),
        Raise(4),
        Unset(&PLACE),
        Type(&LEVEL, "65535"),
        Type(&PLACE, "there"),
        Unset(&LEVEL),
        Raise(5),
    ];
    let run = |step: Use, storage: &mut Storage, f: &mut Sim| match step {
        Type(setting, text) => {
            let mut bytes = [0; MAX_VALUE];
            let length = setting.parse(text, &mut bytes).unwrap();
            storage.set(f, setting.key(), &bytes[..length])
        }
        Unset(setting) => storage.remove(f, setting.key()),
        Raise(own) => epoch::raise_if(true, storage, f, LAMP, own).map(|_| ()),
    };

    // Without a cut, for what there is after each step.
    let mut f = begin.clone();
    f.log.clear();
    let mut storage = Storage::open(&mut f, &places).unwrap();
    let mut states = vec![kept(&mut storage, &mut f)];
    for step in work {
        run(step, &mut storage, &mut f).unwrap();
        states.push(kept(&mut storage, &mut f));
    }
    assert_eq!(states.last(), Some(&(7, "there".into(), 5)));
    let operations = f.log.len();
    assert!(f.log.iter().any(|op| matches!(op, Op::Erase(_))));

    for cut in 0..operations {
        for damage in DAMAGE {
            let mut f = begin.clone();
            f.left = Some((cut, damage));
            let mut storage = Storage::open(&mut f, &places).unwrap();
            let done = work
                .iter()
                .take_while(|step| run(**step, &mut storage, &mut f).is_ok())
                .count();
            assert!(done < work.len());
            f.left = None;
            let mut storage = Storage::open(&mut f, &places).unwrap();
            let now = kept(&mut storage, &mut f);
            assert!(
                now == states[done] || now == states[done + 1],
                "{cut} {damage:?} step {done}: {now:?}"
            );
            // The rest works as if nothing had happened.
            for step in &work[done..] {
                run(*step, &mut storage, &mut f).unwrap();
            }
            assert_eq!(kept(&mut storage, &mut f), *states.last().unwrap());
            assert_eq!(app(&mut f), app_before);
            assert!(f.data[pairing.clone()] == begin.data[pairing.clone()]);
        }
    }
}

#[test]
fn an_image_names_its_epoch() {
    // As it lies in the memory of the chip.
    let bytes = |epoch: Epoch| -> Vec<u8> {
        let mut bytes = b"\x01AurisEpoch\x01".to_vec();
        bytes.extend(epoch.number().to_le_bytes());
        assert_eq!(bytes.len(), size_of::<Epoch>());
        bytes
    };
    let image =
        |parts: &[&[u8]]| Epoch::in_image(&[b"code", &parts.concat()[..], b"more"].concat());
    let (three, four) = (bytes(Epoch::new(3)), bytes(Epoch::new(0x0400_0000)));
    assert_eq!(image(&[]), Ok(None));
    assert_eq!(image(&[&three]), Ok(Some(3)));
    assert_eq!(image(&[b"x", &four]), Ok(Some(0x0400_0000)));
    // The compiler may keep the same constant twice.
    assert_eq!(image(&[&three, b"xyz", &three]), Ok(Some(3)));
    assert_eq!(image(&[&three, &four]), Err(Ambiguous));
    // Cut off at the end.
    assert_eq!(Epoch::in_image(&three[..15]), Ok(None));
}
