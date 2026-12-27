//! Updates without a power cut: what is refused, how one runs, and how it goes on after a break.

mod common;

use auris_boot::{Error as BootError, Flash, Reason, Slot};
use auris_ota::{Boards, Device, Error, Manifest, NotReady, Refusal, SAVE_EVERY};
use common::*;

fn signed(manifest: &Manifest) -> Release {
    let bytes = encode(manifest);
    Release {
        signature: fake_signature(&bytes),
        manifest: bytes,
        image: image(manifest.version[1]).to_vec(),
    }
}

/// Each wrong manifest is refused with its reason, before the program is asked and before
/// anything is written.
#[test]
fn a_wrong_update_is_refused_before_flash_changes() {
    let good = manifest(2);
    let mut wrong_signature = release(2);
    wrong_signature.signature[0] ^= 1;
    let mut changed = release(2);
    let at = changed.manifest.len() - 1;
    changed.manifest[at - 2] ^= 1;
    let mut damaged = release(2);
    damaged.manifest.push(0);
    let max = LAYOUT.max_image();
    let boards = Boards::new(&[1, 2, 4]).unwrap();

    use Refusal::*;
    for (release, refusal) in [
        (damaged, Manifest),
        (wrong_signature, Signature),
        (changed, Signature),
        (signed(&auris_ota::Manifest { key: 6, ..good }), Signature),
        (
            signed(&auris_ota::Manifest {
                product: "lamp2",
                ..good
            }),
            Product,
        ),
        (
            signed(&auris_ota::Manifest { boards, ..good }),
            BoardRevision,
        ),
        (signed(&auris_ota::Manifest { target: 8, ..good }), Target),
        (signed(&auris_ota::Manifest { size: 0, ..good }), Size),
        (
            signed(&auris_ota::Manifest {
                size: SIZE + 2,
                ..good
            }),
            Size,
        ),
        (
            signed(&auris_ota::Manifest {
                size: max + 4,
                ..good
            }),
            Size,
        ),
        (
            signed(&auris_ota::Manifest {
                version: [0, 1, 0],
                ..good
            }),
            SameVersion,
        ),
        (
            signed(&auris_ota::Manifest {
                version: [0, 0, 9],
                ..good
            }),
            OlderVersion,
        ),
        (
            signed(&auris_ota::Manifest { epoch: 1, ..good }),
            OlderEpoch,
        ),
        (
            signed(&auris_ota::Manifest {
                oldest_bootloader: 5,
                ..good
            }),
            Bootloader,
        ),
        (
            signed(&auris_ota::Manifest {
                flash_layout: 2,
                ..good
            }),
            FlashLayout,
        ),
    ] {
        let mut f = from_cable();
        let before = f.data.clone();
        let result = device(Slot::A).begin(&mut f, &release.manifest, &release.signature, |_| {
            panic!("asked before all checks")
        });
        assert_eq!(result.err(), Some(Error::Refused(refusal)));
        assert!(f.log.is_empty() && f.data == before, "{refusal:?}");
    }
}

#[test]
fn the_limits_themselves_are_accepted() {
    for m in [
        Manifest {
            size: LAYOUT.max_image(),
            ..manifest(2)
        },
        Manifest {
            version: [0, 1, 1],
            epoch: 3,
            oldest_bootloader: 0,
            ..manifest(2)
        },
        Manifest {
            version: [1, 0, 0],
            ..manifest(2)
        },
    ] {
        assert!(begin(&mut from_cable(), Slot::A, &signed(&m)).is_ok());
    }
}

#[test]
fn the_program_can_say_no() {
    let r = release(2);
    for no in [NotReady::Busy, NotReady::Power, NotReady::OutputActive] {
        let mut f = from_cable();
        let result = device(Slot::A).begin(&mut f, &r.manifest, &r.signature, |m| {
            assert_eq!(m.version, [0, 2, 0]);
            Err(no)
        });
        assert_eq!(result.err(), Some(Error::Refused(Refusal::NotReady(no))));
        assert!(f.log.is_empty());
    }
}

/// Everything except the selection, the progress and the slot that is not running.
fn untouched(f: &Sim, running: Slot) -> Vec<u8> {
    let mut data = f.data.clone();
    let other = LAYOUT.slot(running.other());
    for part in [
        CHOICE.start..CHOICE.end,
        PROGRESS.start..PROGRESS.end,
        other..other + LAYOUT.slot_size,
    ] {
        data[part.start as usize..part.end as usize].fill(0);
    }
    data
}

#[test]
fn many_updates_in_a_row_with_every_third_one_bad() {
    let mut f = from_cable();
    let mut running = Slot::A;
    let mut current = 1;
    for version in 2..30 {
        let before = untouched(&f, running);
        let r = release(version);
        install(&mut f, running, &r).unwrap();
        assert!(untouched(&f, running) == before);
        let (started, choice) = boot(&mut f);
        assert_eq!((started, choice.reason), (version, Reason::Trial));
        if version % 3 != 0 {
            auris_boot::confirm(&mut f, &LAYOUT, choice.slot).unwrap();
            running = choice.slot;
            current = version;
        }
        let (started, choice) = boot(&mut f);
        assert_eq!((started, choice.reason), (current, Reason::Confirmed));
    }
}

/// The records go through the whole region, so that each sector is erased equally often.
#[test]
fn progress_goes_around_its_region() {
    let mut f = from_cable();
    let r = release(2);
    // Each try ends with wrong bytes in the slot. That is 3 saves, and one to start from zero.
    for round in 0..240 {
        let mut update = begin(&mut f, Slot::A, &r).unwrap();
        assert_eq!(update.written(), 0, "round {round}");
        send(&mut f, &mut update, &r).unwrap();
        f.data[LAYOUT.slot(Slot::B) as usize] ^= 1;
        assert_eq!(update.finish(&mut f), Err(Error::WrongImage));
    }
    // 960 records, 51 in a sector: both sectors in turn, 19 erases in all.
    let erases = |at: u32| f.log.iter().filter(|op| **op == Op::Erase(at)).count();
    let counts: Vec<_> = (PROGRESS.start..PROGRESS.end)
        .step_by(SECTOR)
        .map(erases)
        .collect();
    assert_eq!(counts, [10, 9]);
}

/// While the running firmware is on trial, the other slot is the only way back.
#[test]
fn firmware_on_trial_cannot_update() {
    let mut f = from_cable();
    install(&mut f, Slot::A, &release(2)).unwrap();
    boot(&mut f);
    let before = f.data.clone();
    assert_eq!(begin(&mut f, Slot::B, &release(3)).err(), Some(ON_TRIAL));
    assert!(f.data == before);
    auris_boot::confirm(&mut f, &LAYOUT, Slot::B).unwrap();
    assert!(begin(&mut f, Slot::B, &release(3)).is_ok());
}

#[test]
fn a_damaged_running_slot_keeps_the_other_one() {
    let mut f = from_cable();
    put(&mut f, Slot::B, 0);
    f.data[LAYOUT.slot(Slot::A) as usize] ^= 1;
    let result = begin(&mut f, Slot::A, &release(2));
    assert_eq!(result.err(), Some(Error::Boot(BootError::InvalidImage)));
    assert!(f.log.is_empty());
}

#[test]
fn parts_must_fit_and_come_in_order() {
    let r = release(2);
    let mut f = from_cable();
    let mut update = begin(&mut f, Slot::A, &r).unwrap();
    assert_eq!(update.finish(&mut f), Err(Error::Offset(0)));
    assert_eq!(
        update.write(&mut f, 4, &r.image[4..8]),
        Err(Error::Offset(0))
    );
    for length in [0, 2, SECTOR + 4] {
        let part = &r.image[..length];
        assert_eq!(update.write(&mut f, 0, part), Err(Error::Length));
    }
    // Small parts of changing length, up to the end of each sector.
    let mut length = 4;
    while update.written() < SIZE {
        let at = update.written() as usize;
        let end = (at + length)
            .min((at / SECTOR + 1) * SECTOR)
            .min(r.image.len());
        update.write(&mut f, at as u32, &r.image[at..end]).unwrap();
        // The same part again, as after a lost answer.
        let repeated = update.write(&mut f, at as u32, &r.image[at..end]);
        assert_eq!(repeated, Err(Error::Offset(end as u32)));
        length = length % 2000 + 4;
    }
    assert_eq!(update.write(&mut f, SIZE, &[0; 4]), Err(Error::Length));
    update.finish(&mut f).unwrap();
    assert_eq!(boot(&mut f).0, 2);
}

#[test]
fn an_update_goes_on_where_it_was_saved() {
    let r = release(2);
    let mut f = from_cable();
    let mut update = begin(&mut f, Slot::A, &r).unwrap();
    while update.written() < SAVE_EVERY + 3 * SECTOR as u32 {
        let at = update.written() as usize;
        update
            .write(&mut f, at as u32, &r.image[at..at + SECTOR])
            .unwrap();
    }
    let update = begin(&mut f, Slot::A, &r).unwrap();
    assert_eq!(update.written(), SAVE_EVERY);

    // Any other manifest starts from zero, also for the same image.
    let mut other = f.clone();
    let rebuilt = signed(&Manifest {
        build: "0123abce",
        ..manifest(2)
    });
    assert_eq!(begin(&mut other, Slot::A, &rebuilt).unwrap().written(), 0);

    // So does a slot that no longer holds what was written.
    let mut other = f.clone();
    other.data[(LAYOUT.slot(Slot::B) + SAVE_EVERY) as usize - 1] ^= 1;
    assert_eq!(begin(&mut other, Slot::A, &r).unwrap().written(), 0);

    // Also when another update has changed the slot in between, without saving anything.
    let r3 = release(3);
    let mut update = begin(&mut f, Slot::A, &r3).unwrap();
    update.write(&mut f, 0, &r3.image[..SECTOR]).unwrap();
    assert_eq!(begin(&mut f, Slot::A, &r).unwrap().written(), 0);
    install_and_confirm(&mut f, Slot::A, &r).unwrap();
}

/// The old record goes with the first bytes. It is also gone if a transfer goes on after `finish`
/// has written it and the selection did not work.
#[test]
fn the_record_of_the_other_slot_goes_before_its_image() {
    let r = release(2);
    let record = LAYOUT.image_record(Slot::B);
    let mut f = from_cable();
    put(&mut f, Slot::B, 0);
    let mut update = begin(&mut f, Slot::A, &r).unwrap();
    assert!(!f.log.contains(&Op::Erase(record)));
    f.log.clear();
    update.write(&mut f, 0, &r.image[..SECTOR]).unwrap();
    assert_eq!(
        f.log,
        [
            Op::Erase(record),
            Op::Erase(LAYOUT.slot(Slot::B)),
            Op::Program(LAYOUT.slot(Slot::B)),
        ]
    );
    send(&mut f, &mut update, &r).unwrap();
    update.finish(&mut f).unwrap();
    assert_ne!(read::<60>(&mut f, record), [0xFF; 60]);
    assert_eq!(begin(&mut f, Slot::A, &r).unwrap().written(), SIZE);
    assert_eq!(read::<60>(&mut f, record), [0xFF; 60]);
}

/// A signed manifest does not help a wrong image, and the wrong bytes are not kept.
#[test]
fn a_wrong_image_is_never_selected() {
    let mut r = release(2);
    r.image[70_000] ^= 1;
    let mut f = from_cable();
    let mut update = begin(&mut f, Slot::A, &r).unwrap();
    send(&mut f, &mut update, &r).unwrap();
    assert_eq!(update.finish(&mut f), Err(Error::WrongImage));
    assert_eq!(boot(&mut f).0, 1);
    assert_eq!(begin(&mut f, Slot::A, &r).unwrap().written(), 0);

    // The same update can go on with the right bytes.
    r.image[70_000] ^= 1;
    send(&mut f, &mut update, &r).unwrap();
    update.finish(&mut f).unwrap();
    assert_eq!(boot(&mut f).0, 2);
}

/// Flash that did not keep a write is noticed by the reading back.
#[test]
fn a_bad_write_is_noticed() {
    let r = release(2);
    let mut f = from_cable();
    let mut update = begin(&mut f, Slot::A, &r).unwrap();
    send(&mut f, &mut update, &r).unwrap();
    f.data[LAYOUT.slot(Slot::B) as usize + 9] ^= 4;
    assert_eq!(update.finish(&mut f), Err(Error::WrongImage));
}

#[test]
fn a_version_that_failed_may_come_again() {
    let r = release(2);
    let mut f = from_cable();
    install(&mut f, Slot::A, &r).unwrap();
    assert_eq!(boot(&mut f).0, 2);
    assert_eq!(boot(&mut f).0, 1);
    // All of it is still there, so nothing is sent again.
    assert_eq!(begin(&mut f, Slot::A, &r).unwrap().written(), SIZE);
    install_and_confirm(&mut f, Slot::A, &r).unwrap();
}

/// The other slot was confirmed once, went bad, and the older one took over. The update must
/// not inherit that confirmation, even if the power goes just before it is selected.
#[test]
fn an_old_confirmation_does_not_count_for_a_new_image() {
    let mut f = from_cable();
    install_and_confirm(&mut f, Slot::A, &release(2)).unwrap();
    f.data[LAYOUT.slot(Slot::B) as usize] ^= 1;
    assert_eq!(boot(&mut f).0, 1);
    let r = release(3);
    let mut update = begin(&mut f, Slot::A, &r).unwrap();
    send(&mut f, &mut update, &r).unwrap();
    // The record is written, and the erase of the selection never happens.
    f.left = Some((1, Damage::Nothing));
    update.finish(&mut f).unwrap_err();
    f.left = None;
    assert!(
        auris_boot::check_image(&mut f, &LAYOUT, Slot::B)
            .unwrap()
            .is_some()
    );
    assert_eq!(boot(&mut f).0, 1);
}

/// A device that runs slot B with nothing selected prefers slot A after a reset. An update
/// must not start there before it is selected.
#[test]
fn an_update_from_slot_b_with_nothing_selected_waits_for_its_selection() {
    let mut f = from_cable();
    put(&mut f, Slot::B, 1);
    f.data[LAYOUT.slot(Slot::A) as usize] ^= 1;
    assert_eq!(boot(&mut f).1.slot, Slot::B);
    let r = release(2);
    let mut update = begin(&mut f, Slot::B, &r).unwrap();
    send(&mut f, &mut update, &r).unwrap();
    f.left = Some((1, Damage::Nothing));
    update.finish(&mut f).unwrap_err();
    f.left = None;
    assert!(
        auris_boot::check_image(&mut f, &LAYOUT, Slot::A)
            .unwrap()
            .is_some()
    );
    assert_eq!(boot(&mut f).0, 1);
    let erased = read::<4>(&mut f, CHOICE.start + SECTOR as u32);
    assert_eq!(erased, [0xFF; 4]);
    f.erase_sector(CHOICE.start + SECTOR as u32).unwrap();
    install_and_confirm(&mut f, Slot::B, &r).unwrap();
}

/// Nano has one slot. A program there that tries an update gets a no before anything is even read.
#[test]
fn a_device_with_one_slot_takes_no_update() {
    let nano = auris_chip_esp32::layout::NANO;
    let r = release(2);
    for (layout, progress) in [
        (nano.boot, nano.update_progress),
        (nano.boot, Some(PROGRESS)),
        (LAYOUT, None),
    ] {
        let mut f = from_cable();
        let before = f.data.clone();
        for running in Slot::ALL {
            let device = Device {
                layout,
                progress,
                ..device(running)
            };
            let result = device.begin(&mut f, &r.manifest, &r.signature, |_| {
                panic!("asked although there can be no update")
            });
            assert_eq!(
                result.err(),
                Some(Error::Refused(Refusal::NoUpdates)),
                "{running:?}"
            );
        }
        // Its limited flash is closed too.
        let device = Device {
            layout,
            progress,
            ..device(Slot::A)
        };
        let mut limited = device.limit(&mut f, || ());
        for at in (0..before.len() as u32).step_by(SECTOR) {
            assert!(limited.erase_sector(at).is_err());
            assert!(limited.program(at, &[0; 4]).is_err());
        }
        assert!(f.log.is_empty() && f.data == before);
    }
}
