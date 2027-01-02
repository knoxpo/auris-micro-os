//! A view of one region refuses everything else, before it reaches the flash.

use auris_boot::{Flash, Layout, RangeError::*, Region, RegionError::*, RegionFlash, Slot, SlotB};

const SECTOR: u32 = 0x1000;
const REGION: Region = Region::new(0x2000, 0x5000);

struct Sim {
    data: Vec<u8>,
    /// A byte that no longer takes what is written.
    worn: Option<usize>,
    calls: usize,
}

impl Sim {
    fn new() -> Self {
        Self {
            data: vec![0xFF; 0x8000],
            worn: None,
            calls: 0,
        }
    }
}

impl Flash for Sim {
    type Error = ();
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), ()> {
        self.calls += 1;
        buf.copy_from_slice(&self.data[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
        self.calls += 1;
        for (at, new) in (offset as usize..).zip(data) {
            if self.worn != Some(at) {
                self.data[at] &= new;
            }
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
        self.calls += 1;
        self.data[offset as usize..][..SECTOR as usize].fill(0xFF);
        Ok(())
    }
    fn loadable(&mut self, _: u32, _: u32) -> Result<bool, ()> {
        self.calls += 1;
        Ok(false)
    }
}

#[test]
fn refuses_what_is_not_in_the_region() {
    let mut sim = Sim::new();
    let mut view = RegionFlash::new(&mut sim, REGION, SECTOR, || panic!("nothing was done"));
    // Before it, after it, across both borders, and so far that the end wraps around.
    for (offset, length) in [
        (0, 4),
        (0x1FFC, 4),
        (0x1FFC, 8),
        (0x4FFC, 8),
        (0x5000, 4),
        (0x2000, 0x3004),
        (u32::MAX - 3, 8),
        (0x2000, usize::MAX & !3),
    ] {
        assert_eq!(REGION.check(offset, length, 4), Err(Outside), "{offset:#x}");
        let Some(mut data) = (length < 0x1_0000).then(|| vec![0; length]) else {
            continue;
        };
        assert_eq!(view.read(offset, &mut data), Err(Refused(Outside)));
        assert_eq!(view.program(offset, &data), Err(Refused(Outside)));
        let loadable = view.loadable(offset, length as u32);
        assert_eq!(loadable, Err(Refused(Outside)));
    }
    for offset in [0, 0x1000, 0x5000, 0xFFFF_F000] {
        assert_eq!(view.erase_sector(offset), Err(Refused(Outside)));
    }
    assert_eq!(sim.calls, 0);
}

#[test]
fn refuses_what_is_not_aligned() {
    let mut sim = Sim::new();
    let mut view = RegionFlash::new(&mut sim, REGION, SECTOR, || panic!("nothing was done"));
    for (offset, length) in [(0x2001, 4), (0x2002, 4), (0x2000, 3), (0x2004, 5)] {
        let mut data = vec![0; length];
        assert_eq!(view.read(offset, &mut data), Err(Refused(Misaligned)));
        assert_eq!(view.program(offset, &data), Err(Refused(Misaligned)));
        let loadable = view.loadable(offset, length as u32);
        assert_eq!(loadable, Err(Refused(Misaligned)));
    }
    for offset in [0x2004, 0x2100, 0x3800] {
        assert_eq!(view.erase_sector(offset), Err(Refused(Misaligned)));
    }
    assert_eq!(sim.calls, 0);
}

#[test]
fn uses_the_whole_region_and_nothing_else() {
    let mut sim = Sim::new();
    sim.data.fill(0);
    let mut pauses = 0;
    let mut view = RegionFlash::new(&mut sim, REGION, SECTOR, || pauses += 1);
    for sector in (REGION.start..REGION.end).step_by(SECTOR as usize) {
        view.erase_sector(sector).unwrap();
    }
    let data: Vec<u8> = (0..REGION.size())
        .map(|n| (n * 7 + n / 256) as u8)
        .collect();
    view.program(REGION.start, &data).unwrap();
    let mut back = vec![0; data.len()];
    view.read(REGION.start, &mut back).unwrap();
    assert_eq!(back, data);
    // One for each of the three sectors erased, one for each written, and one while it reads past 0x4000.
    assert_eq!(pauses, 7);
    assert!(sim.data[..0x2000].iter().all(|&b| b == 0));
    assert!(sim.data[0x5000..].iter().all(|&b| b == 0));
}

#[test]
fn pauses_once_a_sector_is_complete() {
    let mut sim = Sim::new();
    let pauses = std::cell::Cell::new(0);
    let mut view = RegionFlash::new(&mut sim, REGION, SECTOR, || pauses.set(pauses.get() + 1));
    // Written in small pieces, as an update arrives.
    for n in 0..5 {
        assert_eq!(pauses.get(), n / 4);
        view.program(REGION.start + n * 1024, &[1; 1024]).unwrap();
    }
    // Across a border without starting on one.
    view.program(0x3FF0, &[1; 32]).unwrap();
    assert_eq!(pauses.get(), 2);
}

#[test]
fn pauses_while_it_reads_much() {
    let mut sim = Sim::new();
    let pauses = std::cell::Cell::new(0);
    let mut view = RegionFlash::new(&mut sim, REGION, SECTOR, || pauses.set(pauses.get() + 1));
    for (at, expected) in (REGION.start..REGION.end)
        .step_by(1000)
        .zip([0; 8].into_iter().chain([1; 5]))
    {
        let length = 1000.min(REGION.end - at) as usize;
        view.read(at, &mut vec![0; length]).unwrap();
        assert_eq!(pauses.get(), expected, "{at:#x}");
    }
}

#[test]
fn notices_what_flash_did_not_keep() {
    let mut sim = Sim::new();
    // Far enough in that the first part read back is right.
    sim.worn = Some(0x2000 + 700);
    let mut view = RegionFlash::new(&mut sim, REGION, SECTOR, || ());
    assert_eq!(view.program(0x2000, &[0x55; 1024]), Err(NotKept));
    assert_eq!(view.program(0x3000, &[0x0F; 4]), Ok(()));
    // Clearing more bits is fine, but setting some needs an erase.
    assert_eq!(view.program(0x3000, &[0x0E; 4]), Ok(()));
    assert_eq!(view.program(0x3000, &[0xF0; 4]), Err(NotKept));
}

#[test]
fn a_slot_region_is_that_slot_with_its_image_record() {
    let layout = Layout {
        slot_a: 0x2000,
        slot_b: Some(SlotB {
            start: 0x6000,
            selection: [0x0000, 0x1000],
        }),
        slot_size: 0x4000,
        sector_size: SECTOR,
        target: 0,
    };
    assert_eq!(layout.slot_region(Slot::A), Region::new(0x2000, 0x6000));
    assert_eq!(layout.slot_region(Slot::B), Region::new(0x6000, 0xA000));
    assert_eq!(layout.slots(), Slot::ALL);
    let one = Layout {
        slot_b: None,
        ..layout
    };
    assert_eq!(one.slots(), [Slot::A]);
    assert_eq!(one.slot_region(Slot::A), Region::new(0x2000, 0x6000));
}

const LAYOUT: Layout = Layout {
    slot_a: 0x4000,
    slot_b: Some(SlotB {
        start: 0x8000,
        selection: [0x1000, 0x2000],
    }),
    slot_size: 0x4000,
    sector_size: SECTOR,
    target: 0,
};
const PROGRESS: Region = Region::new(0x3000, 0x4000);
const FLASH_END: u32 = 0xE000;

/// Tries every word and every sector of flash. An update may write its four parts, and may also
/// read the running slot. The rest is refused, on both sides of every border.
#[test]
fn an_update_writes_only_its_parts_and_reads_the_running_slot() {
    for running in Slot::ALL {
        let parts = [
            (0x1000, 0x2000),
            (0x2000, 0x3000),
            (0x3000, 0x4000),
            (
                LAYOUT.slot(running.other()),
                LAYOUT.slot(running.other()) + 0x4000,
            ),
        ];
        let own = (LAYOUT.slot(running), LAYOUT.slot(running) + 0x4000);
        let inside = |from: u32, length: u32, (start, end): (u32, u32)| {
            from >= start && from + length <= end
        };
        let mut sim = Sim::new();
        sim.data = vec![0; FLASH_END as usize];
        sim.data[own.0 as usize..own.1 as usize].fill(0x5A);
        let mut view = RegionFlash::for_update(&mut sim, &LAYOUT, running, Some(PROGRESS), || ());
        for sector in (0..FLASH_END).step_by(SECTOR as usize) {
            let may = parts.iter().any(|&part| inside(sector, SECTOR, part));
            let wanted = if may { Ok(()) } else { Err(Refused(Outside)) };
            assert_eq!(view.erase_sector(sector), wanted, "{running:?} {sector:#x}");
        }
        for at in (0..FLASH_END - 8).step_by(4) {
            for length in [4, 8] {
                let may = parts.iter().any(|&part| inside(at, length, part));
                let wanted = if may { Ok(()) } else { Err(Refused(Outside)) };
                let data = [0xFF; 8];
                let result = view.program(at, &data[..length as usize]);
                assert_eq!(result, wanted, "{running:?} {at:#x}");

                let may = may || inside(at, length, own);
                let mut back = [0; 8];
                let result = view.read(at, &mut back[..length as usize]);
                assert_eq!(result.is_ok(), may, "{running:?} {at:#x}");
                let result = view.loadable(at, length);
                assert_eq!(result.is_ok(), may, "{running:?} {at:#x}");
            }
        }
        assert_eq!(view.program(own.0 + 2, &[0; 4]), Err(Refused(Outside)));
        assert_eq!(view.read(own.0 + 2, &mut [0; 4]), Err(Refused(Misaligned)));
        assert_eq!(view.program(0x3002, &[0; 4]), Err(Refused(Misaligned)));
        for (at, byte) in sim.data.iter().enumerate() {
            let at = at as u32;
            let wanted = if parts.iter().any(|&part| inside(at, 1, part)) {
                0xFF
            } else if inside(at, 1, own) {
                0x5A
            } else {
                0
            };
            assert_eq!(*byte, wanted, "{running:?} {at:#x}");
        }
    }
}

/// A mistake in the regions does not open the running slot.
#[test]
fn the_running_slot_stays_closed_if_another_region_covers_it() {
    let mut sim = Sim::new();
    let progress = Region::new(0x3000, 0x5000);
    let mut view = RegionFlash::for_update(&mut sim, &LAYOUT, Slot::A, Some(progress), || ());
    assert_eq!(view.erase_sector(0x4000), Err(Refused(Outside)));
    assert_eq!(view.program(0x4000, &[0; 4]), Err(Refused(Outside)));
    assert_eq!(view.program(0x3FFC, &[0; 8]), Err(Refused(Outside)));
    assert_eq!(view.program(0x3FFC, &[0; 4]), Ok(()));
    assert_eq!(view.erase_sector(0x3000), Ok(()));
}

/// Without slot B or without a place for the progress, there is no update, so nothing is open but the
/// running slot, and that only to read.
#[test]
fn without_updates_nothing_can_be_written() {
    let one = Layout {
        slot_b: None,
        ..LAYOUT
    };
    for (layout, progress) in [(one, None), (one, Some(PROGRESS)), (LAYOUT, None)] {
        let mut sim = Sim::new();
        sim.data = vec![0; FLASH_END as usize];
        let mut view = RegionFlash::for_update(&mut sim, &layout, Slot::A, progress, || ());
        for sector in (0..FLASH_END).step_by(SECTOR as usize) {
            assert_eq!(view.erase_sector(sector), Err(Refused(Outside)));
            assert_eq!(view.program(sector, &[0; 4]), Err(Refused(Outside)));
            let own = (0x4000..0x8000).contains(&sector);
            assert_eq!(view.read(sector, &mut [0; 4]).is_ok(), own, "{sector:#x}");
        }
        assert_eq!(sim.data, vec![0; FLASH_END as usize]);
    }
}

/// A disk for files knows its flash only through `dyn`. Nothing there can say that a program may start.
#[test]
fn flash_behind_dyn_reads_and_writes_but_loads_nothing() {
    struct Loads(Sim);
    impl Flash for Loads {
        type Error = ();
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), ()> {
            self.0.read(offset, buf)
        }
        fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
            self.0.program(offset, data)
        }
        fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
            self.0.erase_sector(offset)
        }
    }
    let mut flash = Loads(Sim::new());
    let mut known = &mut flash;
    assert_eq!(Flash::loadable(&mut known, 0x2000, 4), Ok(true));

    let mut hidden: &mut dyn Flash<Error = ()> = &mut flash;
    let mut view = RegionFlash::new(&mut hidden, REGION, SECTOR, || ());
    view.program(0x2000, &[1; 4]).unwrap();
    let mut back = [0; 4];
    view.read(0x2000, &mut back).unwrap();
    assert_eq!(back, [1; 4]);
    view.erase_sector(0x2000).unwrap();
    view.read(0x2000, &mut back).unwrap();
    assert_eq!(back, [0xFF; 4]);
    assert_eq!(view.loadable(0x2000, 4), Ok(false));
}
