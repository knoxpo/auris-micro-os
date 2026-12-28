//! The test builds of `scripts/update_test.sh` stop at a numbered point of an update. This checks that
//! they would stop at the right operations, with whole updates in simulated flash. The numbers are those
//! of `power_cut.rs`. Points 7 and 8 have no operation of their own.

mod common;

use auris_boot::{Flash, Reason, Slot};
use auris_chip_esp32::{
    SETTINGS,
    cut_points::{Finder, Operation},
};
use auris_ota::epoch;
use common::*;

/// Passes everything on in pages, as the ESP32 does, and notes the point of each operation.
struct Watched<'a> {
    sim: &'a mut Sim,
    finder: Finder,
    running: Option<Slot>,
    found: Vec<(u8, Operation)>,
}

impl<'a> Watched<'a> {
    /// Each start of the chip forgets what was before.
    fn new(sim: &'a mut Sim, running: Option<Slot>) -> Self {
        Self {
            sim,
            finder: Finder::new(),
            running,
            found: Vec::new(),
        }
    }

    fn note(&mut self, operation: Operation) {
        let point = self
            .finder
            .next(&LAYOUT, Some(PROGRESS), SETTINGS, self.running, operation);
        self.found.extend(point.map(|point| (point, operation)));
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
            self.note(Operation::Program(at, part.len()));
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
