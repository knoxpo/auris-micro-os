//! The test builds of `scripts/update_test.sh` stop at a numbered point of an update. This checks that
//! they would stop at the right operations, with whole updates in simulated flash. The numbers are those
//! of `power_cut.rs`. Points 7 and 8 have no operation of their own.

mod common;

use auris_boot::{Flash, Reason, Slot};
use auris_chip_esp32::{
    SETTINGS,
    cut_points::{Finder, Operation, step, steps},
};
use auris_ota::epoch;
use common::*;

/// Passes everything on in pages, as the ESP32 does, and notes the point of each operation.
struct Watched<'a> {
    sim: &'a mut Sim,
    finder: Finder,
    running: Option<Slot>,
    found: Vec<(u8, Operation)>,
    /// Each write at a point: what flash held before it, and what it stores where.
    writes: Vec<(u8, Sim, u32, Vec<u8>)>,
}

impl<'a> Watched<'a> {
    /// Each start of the chip forgets what was before.
    fn new(sim: &'a mut Sim, running: Option<Slot>) -> Self {
        Self {
            sim,
            finder: Finder::new(),
            running,
            found: Vec::new(),
            writes: Vec::new(),
        }
    }

    fn note(&mut self, operation: Operation) -> Option<u8> {
        let point = self
            .finder
            .next(&LAYOUT, Some(PROGRESS), SETTINGS, self.running, operation);
        self.found.extend(point.map(|point| (point, operation)));
        point
    }

    fn count(&self, point: u8) -> usize {
        self.found.iter().filter(|(p, _)| *p == point).count()
    }
}

impl Flash for Watched<'_> {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        for (at, part) in (offset..).step_by(256).zip(buf.chunks_mut(256)) {
            self.note(Operation::Read(at));
            self.sim.read(at, part)?;
        }
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        for (at, part) in (offset..).step_by(256).zip(data.chunks(256)) {
            if let Some(point @ 3..) = self.note(Operation::Program(at, part.len())) {
                self.writes
                    .push((point, self.sim.clone(), at, part.to_vec()));
            }
            self.sim.program(at, part)?;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        self.note(Operation::Erase(offset));
        self.sim.erase_sector(offset)
    }
}

/// One update from `running` to the other slot, with everything that the chip does for it.
fn update(sim: &mut Sim, running: Slot, version: u16) {
    let (new, release) = (running.other(), release(version));
    let record = LAYOUT.image_record(new);

    let mut f = Watched::new(sim, Some(running));
    let device = device(running);
    let mut limited = device.limit(&mut f, || ());
    let begin = device.begin(&mut limited, &release.manifest, &release.signature, |_| {
        Ok(())
    });
    let mut update = begin.unwrap();
    send(&mut limited, &mut update, &release).unwrap();
    assert!(!f.finder.is_selected());
    // The transfer is points 1 and 2 only. The first erase is the one of the old record.
    assert!(f.found.iter().all(|(point, _)| matches!(point, 1 | 2)));
    assert_eq!(f.found[0], (1, Operation::Erase(record)));
    assert_eq!(f.count(1), 35);
    assert_eq!(f.count(2), SIZE.div_ceil(256) as usize);

    f.found.clear();
    let mut limited = device.limit(&mut f, || ());
    update.finish(&mut limited).unwrap();
    let points: Vec<_> = f.found.iter().map(|(point, _)| *point).collect();
    assert_eq!(points, [3, 4, 5, 6]);
    assert_eq!(f.found[0].1, Operation::Read(LAYOUT.slot(new)));
    assert_eq!(f.found[1].1, Operation::Program(record, 60));
    assert!(f.finder.is_selected());

    let mut f = Watched::new(sim, None);
    let choice = auris_boot::choose(&mut f, &LAYOUT).unwrap();
    assert_eq!((choice.slot, choice.reason), (new, Reason::Trial));
    assert_eq!(f.found.len(), 1);
    assert_eq!(f.count(11), 1);

    let mut f = Watched::new(sim, Some(new));
    let own = u32::from(version) + 1;
    let raise = |f: &mut Watched| epoch::raise_in(f, SETTINGS, &LAYOUT, new, "lamp", own, || ());
    raise(&mut f).unwrap();
    assert_eq!(f.found, [], "nothing counts before the confirmation");
    auris_boot::confirm(&mut f, &LAYOUT, new).unwrap();
    assert_eq!((f.found.len(), f.count(9)), (1, 1));
    assert_eq!(raise(&mut f).unwrap().epoch, own);
    // The epoch is one or two values, and each of them three writes: a head, the data and a mark.
    assert!(f.count(10) >= 3, "{:x?}", f.found);
    assert_eq!(f.found.len(), 1 + f.count(10));

    // A plain start is no point.
    let mut f = Watched::new(sim, None);
    auris_boot::choose(&mut f, &LAYOUT).unwrap();
    assert_eq!(f.found, []);
}

#[test]
fn each_point_is_found_once_and_in_order() {
    let mut sim = from_cable();
    sim.data[SETTINGS.start as usize..SETTINGS.end as usize].fill(0xFF);
    // The first one also has to confirm the running slot first, which is no point.
    update(&mut sim, Slot::A, 2);
    update(&mut sim, Slot::B, 3);
    update(&mut sim, Slot::A, 4);
}

/// Point 3 is the check of the whole image, and not the look at what is there after a break.
#[test]
fn going_on_after_a_break_is_not_the_check() {
    let mut sim = from_cable();
    let (device, release) = (device(Slot::A), release(2));
    let begin = |f: &mut Watched| {
        device
            .begin(
                &mut device.limit(f, || ()),
                &release.manifest,
                &release.signature,
                |_| Ok(()),
            )
            .unwrap()
    };
    let mut f = Watched::new(&mut sim, Some(Slot::A));
    let mut update = begin(&mut f);
    let mut limited = device.limit(&mut f, || ());
    send(&mut limited, &mut update, &release).unwrap();
    // The record is erased only if there is one.
    let mut f = Watched::new(&mut sim, Some(Slot::A));
    let mut update = begin(&mut f);
    assert_eq!((update.written(), f.found.len()), (SIZE, 0));
    // The next read of the slot is the check.
    update.finish(&mut device.limit(&mut f, || ())).unwrap();
    let points: Vec<_> = f.found.iter().map(|(point, _)| *point).collect();
    assert_eq!(points, [3, 4, 5, 6]);
}

#[test]
fn small_steps_store_the_same() {
    let data: Vec<u8> = (0..=255).chain([0xFF; 4]).chain([0; 4]).collect();
    let mut flash = vec![0xFF; data.len()];
    for number in 0..steps(&data) {
        let (at, bytes) = step(&data, number).unwrap();
        let before = steps(&flash);
        for (cell, byte) in flash[at as usize..].iter_mut().zip(bytes) {
            assert_eq!(byte & !*cell, 0, "it would need an erase");
            *cell &= byte;
        }
        assert_eq!(steps(&flash), before + 1, "each step changes one bit");
        assert_eq!(flash == data, number + 1 == steps(&data));
    }
    assert_eq!(step(&data, steps(&data)), None);
}

/// Every state in which the test build can leave a write that it splits into small steps, and what has to
/// start then. scripts/cut_points.py expects the same of a device.
#[test]
fn a_write_in_small_steps_can_end_anywhere() {
    let mut sim = from_cable();
    sim.data[SETTINGS.start as usize..SETTINGS.end as usize].fill(0xFF);
    let mut writes = Vec::new();

    let mut f = Watched::new(&mut sim, Some(Slot::A));
    let (device, release) = (device(Slot::A), release(2));
    let mut limited = device.limit(&mut f, || ());
    let begin = device.begin(&mut limited, &release.manifest, &release.signature, |_| {
        Ok(())
    });
    let mut update = begin.unwrap();
    send(&mut limited, &mut update, &release).unwrap();
    update.finish(&mut limited).unwrap();
    writes.append(&mut f.writes);
    let mut f = Watched::new(&mut sim, None);
    auris_boot::choose(&mut f, &LAYOUT).unwrap();
    writes.append(&mut f.writes);
    let mut f = Watched::new(&mut sim, Some(Slot::B));
    let raise = |f: &mut Watched| epoch::raise_in(f, SETTINGS, &LAYOUT, Slot::B, "lamp", 3, || ());
    auris_boot::confirm(&mut f, &LAYOUT, Slot::B).unwrap();
    raise(&mut f).unwrap();
    writes.append(&mut f.writes);

    let mut seen: Vec<_> = writes.iter().map(|(point, ..)| *point).collect();
    seen.dedup();
    assert_eq!(seen, [4, 6, 11, 9, 10]);
    for (point, before, at, data) in writes {
        let mut sim = before;
        for number in 0..steps(&data) {
            let (word, bytes) = step(&data, number).unwrap();
            sim.program(at + word, &bytes).unwrap();
            let mut after = sim.clone();
            let choice = auris_boot::choose(&mut after, &LAYOUT).unwrap();
            let whole = number + 1 == steps(&data);
            let expected = match point {
                // Before the last bit, the new version is not selected, not confirmed, or not yet tried.
                6 if whole => (Slot::B, Reason::Trial),
                9 if whole => (Slot::B, Reason::Confirmed),
                11 if !whole => (Slot::B, Reason::Trial),
                10 => (Slot::B, Reason::Confirmed),
                _ => (Slot::A, choice.reason),
            };
            let told = format!("point {point}, step {number}");
            assert_eq!((choice.slot, choice.reason), expected, "{told}");
            if point == 10 {
                let mut f = Watched::new(&mut after, Some(Slot::B));
                assert_eq!(raise(&mut f).unwrap().epoch, 3, "{told}");
            }
        }
    }
}
