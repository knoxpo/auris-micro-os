//! Cuts the power at every write and erase of an update, with four kinds of damage. The numbers
//! of the points are those of the plan. Point 10, moving the settings, belongs to the settings.

mod common;

use auris_boot::{Reason, Slot};
use auris_ota::SAVE_EVERY;
use common::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Point {
    /// Before the first erase of the slot, the running slot is confirmed if it is not yet.
    KeepRunning,
    SlotErase,
    SlotWrite,
    SaveProgress,
    /// The last save, after which only the check is left.
    BeforeCheck,
    /// The image record, written once the image is checked.
    AfterCheck,
    SelectionErase,
    SelectionWrite,
    MarkTried,
    Confirm,
}

/// Runs the update once without a cut and says for each write and erase where it belongs.
fn points(start: &Sim, running: Slot) -> Vec<(Op, Point)> {
    let mut f = start.clone();
    f.log.clear();
    install_and_confirm(&mut f, running, &release(2)).unwrap();
    let slot = LAYOUT.slot(running.other());
    let record = LAYOUT.image_record(running.other());
    let in_slot = |at: u32| (slot..slot + LAYOUT.slot_size).contains(&at);
    let first = f
        .log
        .iter()
        .position(|op| *op == Op::Erase(record))
        .unwrap();
    let last_data = f
        .log
        .iter()
        .rposition(|op| matches!(op, Op::Program(at) if in_slot(*at) && *at != record))
        .unwrap();
    let selected = f.log.len() - 3;
    let points: Vec<_> = f
        .log
        .iter()
        .enumerate()
        .map(|(i, &op)| {
            let point = match op {
                _ if i < first => Point::KeepRunning,
                Op::Program(at) if at == record => Point::AfterCheck,
                Op::Erase(at) if in_slot(at) => Point::SlotErase,
                Op::Program(at) if in_slot(at) => Point::SlotWrite,
                Op::Erase(at) | Op::Program(at) if (PROGRESS.start..PROGRESS.end).contains(&at) => {
                    if i > last_data {
                        Point::BeforeCheck
                    } else {
                        Point::SaveProgress
                    }
                }
                Op::Erase(_) => Point::SelectionErase,
                Op::Program(_) if i == selected => Point::SelectionWrite,
                Op::Program(_) if i == selected + 1 => Point::MarkTried,
                Op::Program(_) => Point::Confirm,
            };
            (op, point)
        })
        .collect();
    let count = |point| points.iter().filter(|(_, p)| *p == point).count();
    // 34 sectors of the image and the one with the record, and 3 saves.
    assert_eq!(count(Point::SlotErase), 35);
    assert_eq!(count(Point::SlotWrite), 34);
    assert_eq!(count(Point::AfterCheck), 1);
    assert_eq!(count(Point::BeforeCheck), 1);
    assert_eq!(count(Point::SelectionErase), 1);
    assert_eq!(count(Point::SelectionWrite), 1);
    assert_eq!(count(Point::MarkTried), 1);
    assert_eq!(count(Point::Confirm), 1);
    points
}

/// The states of a device that can take version 2, each with version 1 running.
fn starts() -> Vec<(&'static str, Sim, Slot)> {
    let cable = from_cable();

    // Both selection records are in use, and slot B runs.
    let mut second = from_cable();
    put(&mut second, Slot::A, 0);
    install_and_confirm(&mut second, Slot::A, &release(1)).unwrap();

    // The last update failed its trial.
    let mut failed = from_cable();
    install(&mut failed, Slot::A, &release(3)).unwrap();
    assert_eq!(boot(&mut failed).0, 3);
    assert_eq!(boot(&mut failed).0, 1);

    // The newer slot was confirmed and then went bad.
    let mut damaged = from_cable();
    install_and_confirm(&mut damaged, Slot::A, &release(3)).unwrap();
    damaged.data[LAYOUT.slot(Slot::B) as usize] ^= 1;
    assert_eq!(boot(&mut damaged).0, 1);

    // Slot B runs with nothing selected, because slot A is bad.
    let mut unselected = from_cable();
    put(&mut unselected, Slot::B, 1);
    unselected.data[LAYOUT.slot(Slot::A) as usize] ^= 1;

    vec![
        ("from the cable", cable, Slot::A),
        ("slot B", second, Slot::B),
        ("after a failed update", failed, Slot::A),
        ("other slot damaged", damaged, Slot::A),
        ("slot B, not selected", unselected, Slot::B),
    ]
}

/// Cuts the power at every operation of these points and checks everything that can follow.
fn cut_at(wanted: &[Point]) {
    for (number, (name, start, running)) in starts().into_iter().enumerate() {
        let points = points(&start, running);
        let mut cuts = 0;
        for (at, (op, point)) in points.iter().enumerate() {
            // Every sector of the slot for the first two devices. The others differ only at the
            // start of the update.
            if !wanted.contains(point) || (number >= 2 && cuts == 4 * DAMAGE.len()) {
                continue;
            }
            for damage in DAMAGE {
                let mut f = start.clone();
                f.left = Some((at, damage));
                install_and_confirm(&mut f, running, &release(2)).unwrap_err();
                f.left = None;
                let told = format!("{name}: {point:?} {op:?} {damage:?}");
                let selected = matches!(
                    point,
                    Point::SelectionWrite | Point::MarkTried | Point::Confirm
                );
                after_the_cut(
                    &f,
                    running,
                    selected,
                    saved_before(&points, at, damage),
                    &told,
                );
                cuts += 1;
            }
        }
        // Only some devices have to confirm the running slot first.
        assert!(cuts > 0 || wanted == [Point::KeepRunning], "{name}");
    }
}

/// How much of the image an update has to find again.
fn saved_before(points: &[(Op, Point)], cut: usize, damage: Damage) -> u32 {
    let is_save = |(op, point): &&(Op, Point)| {
        matches!(op, Op::Program(_)) && matches!(point, Point::SaveProgress | Point::BeforeCheck)
    };
    let end = if matches!(damage, Damage::All) {
        cut + 1
    } else {
        cut
    };
    let saves = points[..end].iter().filter(is_save).count() as u32;
    (saves * SAVE_EVERY).min(SIZE)
}

fn after_the_cut(f: &Sim, running: Slot, selected: bool, saved: u32, told: &str) {
    // A second cut during the start that follows.
    for (at, damage) in [
        (0, DAMAGE[0]),
        (0, DAMAGE[1]),
        (0, DAMAGE[2]),
        (0, DAMAGE[3]),
    ] {
        let mut g = f.clone();
        g.left = Some((at, damage));
        let _ = auris_boot::choose(&mut g, &LAYOUT);
        g.left = None;
        let (version, _) = boot(&mut g);
        assert!(version == 1 || (selected && version == 2), "{told}");
        // Nothing confirms, so it has to settle.
        boot(&mut g);
        assert_eq!(boot(&mut g), boot(&mut g), "{told}");
    }

    let mut f = f.clone();
    let (version, choice) = boot(&mut f);
    if version == 2 {
        // It starts only once selected, and first on trial.
        assert!(selected, "{told}");
        if choice.reason == Reason::Trial {
            assert_eq!(
                begin(&mut f, choice.slot, &release(3)).err(),
                Some(ON_TRIAL)
            );
            auris_boot::confirm(&mut f, &LAYOUT, choice.slot).unwrap();
        }
        assert_eq!(boot(&mut f).1.reason, Reason::Confirmed, "{told}");
        return;
    }
    assert_eq!((version, choice.slot), (1, running), "{told}");

    // Another update starts from zero.
    let mut g = f.clone();
    assert_eq!(begin(&mut g, running, &release(4)).unwrap().written(), 0);
    install_and_confirm(&mut g, running, &release(4)).unwrap();
    assert_eq!(boot(&mut g).0, 4, "{told}");

    // The same one goes on.
    let mut update = begin(&mut f, running, &release(2)).unwrap();
    assert_eq!(update.written(), saved, "{told}");
    send(&mut f, &mut update, &release(2)).unwrap();
    update.finish(&mut f).unwrap();
    let (version, choice) = boot(&mut f);
    assert_eq!((version, choice.reason), (2, Reason::Trial), "{told}");
    auris_boot::confirm(&mut f, &LAYOUT, choice.slot).unwrap();
    assert_eq!(boot(&mut f).1.reason, Reason::Confirmed, "{told}");
}

#[test]
fn point_1_slot_erase() {
    cut_at(&[Point::SlotErase]);
}

#[test]
fn point_2_slot_write() {
    cut_at(&[Point::SlotWrite]);
}

#[test]
fn point_3_after_the_last_block_before_the_check() {
    cut_at(&[Point::BeforeCheck]);
}

#[test]
fn point_4_after_the_check_before_selection() {
    cut_at(&[Point::AfterCheck]);
}

#[test]
fn point_5_erase_of_the_selection_sector() {
    cut_at(&[Point::SelectionErase]);
}

#[test]
fn point_6_write_of_the_selection_sector() {
    cut_at(&[Point::SelectionWrite]);
}

/// Nothing is being written then, so this is a plain reset.
#[test]
fn point_7_after_selection_before_restart() {
    for (name, mut f, running) in starts() {
        install(&mut f, running, &release(2)).unwrap();
        let (version, choice) = boot(&mut f);
        assert_eq!((version, choice.reason), (2, Reason::Trial), "{name}");
        auris_boot::confirm(&mut f, &LAYOUT, choice.slot).unwrap();
        assert_eq!(boot(&mut f).0, 2, "{name}");
    }
}

/// The one trial is used up, so the old version returns, and the update can be tried again.
#[test]
fn point_8_first_start_before_confirmation() {
    for (name, mut f, running) in starts() {
        install(&mut f, running, &release(2)).unwrap();
        assert_eq!(boot(&mut f).0, 2, "{name}");
        after_the_cut(&f, running, true, SIZE, name);
        assert_eq!(boot(&mut f).0, 1, "{name}");
    }
}

#[test]
fn point_9_write_of_the_confirmation() {
    cut_at(&[Point::Confirm]);
}

#[test]
fn point_11_the_bootloader_marks_the_image_as_tried() {
    cut_at(&[Point::MarkTried]);
}

/// Two more places where flash changes, which the plan does not number.
#[test]
fn saving_the_progress_and_confirming_the_running_slot() {
    cut_at(&[Point::SaveProgress]);
    cut_at(&[Point::KeepRunning]);
}

/// The power goes again and again, each time after 40 more operations. The update still ends.
#[test]
fn an_update_ends_in_spite_of_many_cuts() {
    let r = release(2);
    for damage in DAMAGE {
        let mut f = from_cable();
        let mut tries = 0;
        loop {
            tries += 1;
            f.left = Some((40, damage));
            let done = install(&mut f, Slot::A, &r).is_ok();
            f.left = None;
            if done {
                break;
            }
            assert_eq!(boot(&mut f).0, 1);
        }
        // 64 KiB take 32 operations, so each try saves once.
        assert_eq!(tries, 3, "{damage:?}");
        assert_eq!(boot(&mut f).0, 2);
    }
}

/// A save that was cut leaves a place in the log that cannot be written again.
#[test]
fn progress_is_saved_again_after_a_cut_save() {
    let r = release(2);
    let start = from_cable();
    let points = points(&start, Slot::A);
    let save = points
        .iter()
        .rposition(|(op, p)| matches!(op, Op::Program(_)) && *p == Point::SaveProgress)
        .unwrap();
    for damage in DAMAGE {
        let mut f = start.clone();
        f.left = Some((save, damage));
        install(&mut f, Slot::A, &r).unwrap_err();
        f.left = None;
        // Another update, because the same one would write the same bytes there again.
        let r = release(3);
        let mut update = begin(&mut f, Slot::A, &r).unwrap();
        for (i, part) in r.image[..SAVE_EVERY as usize].chunks(SECTOR).enumerate() {
            update.write(&mut f, (i * SECTOR) as u32, part).unwrap();
        }
        let update = begin(&mut f, Slot::A, &r).unwrap();
        assert_eq!(update.written(), SAVE_EVERY, "{damage:?}");
    }
}
