//! Runs updates against simulated flash and cuts the power at every operation.

use auris_boot::*;
use sha2::{Digest, Sha256};

const SECTOR: usize = 4096;
const LAYOUT: Layout = Layout {
    slot_a: 0x2000,
    slot_b: Some(SlotB {
        start: 0x6000,
        selection: [0, 0x1000],
    }),
    slot_size: 0x4000,
    sector_size: SECTOR as u32,
    target: 7,
};

#[derive(Debug, PartialEq, Eq)]
struct PowerCut;

/// How much of the interrupted operation reached the flash.
#[derive(Clone, Copy, Debug)]
enum Damage {
    Nothing,
    Half,
    Scrambled,
    All,
}
const DAMAGE: [Damage; 4] = [
    Damage::Nothing,
    Damage::Half,
    Damage::Scrambled,
    Damage::All,
];

#[derive(Clone)]
struct Sim {
    data: Vec<u8>,
    /// Writes and erases left before the power goes.
    left: Option<(usize, Damage)>,
}

impl Sim {
    fn new() -> Self {
        Self {
            data: vec![0xFF; 0xA000],
            left: None,
        }
    }

    fn apply(&mut self, at: usize, new: Vec<u8>) -> Result<(), PowerCut> {
        let len = new.len();
        let cut = match &mut self.left {
            None => None,
            Some((0, damage)) => Some(*damage),
            Some((n, _)) => {
                *n -= 1;
                None
            }
        };
        let old = self.data[at..at + len].to_vec();
        for i in 0..len {
            self.data[at + i] = match cut {
                None | Some(Damage::All) => new[i],
                Some(Damage::Nothing) => old[i],
                Some(Damage::Half) => {
                    if i < len / 2 {
                        new[i]
                    } else {
                        old[i]
                    }
                }
                // Each bit that was changing may or may not have made it.
                Some(Damage::Scrambled) => {
                    let mask = (i as u8).wrapping_mul(0x9D) ^ 0x5A;
                    (new[i] & mask) | (old[i] & !mask)
                }
            };
        }
        if cut.is_some() { Err(PowerCut) } else { Ok(()) }
    }

    fn write_image(&mut self, slot: Slot, version: u16) -> Result<(), Error<PowerCut>> {
        let body = body(version);
        let base = LAYOUT.slot(slot);
        // The record goes first, so an old one cannot vouch for a half-written image.
        self.erase_sector(LAYOUT.image_record(slot))?;
        for at in (0..LAYOUT.max_image()).step_by(SECTOR) {
            self.erase_sector(base + at)?;
        }
        for (i, part) in body.chunks(1024).enumerate() {
            self.program(base + i as u32 * 1024, part)?;
        }
        self.program(LAYOUT.image_record(slot), &record(version, 7).to_bytes())?;
        Ok(())
    }
}

impl Flash for Sim {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        assert!(offset.is_multiple_of(4) && buf.len().is_multiple_of(4));
        buf.copy_from_slice(&self.data[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        assert!(offset.is_multiple_of(4) && data.len().is_multiple_of(4));
        let at = offset as usize;
        let new = data
            .iter()
            .zip(&self.data[at..])
            .map(|(n, o)| n & o)
            .collect();
        self.apply(at, new)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        assert_eq!(offset as usize % SECTOR, 0);
        self.apply(offset as usize, vec![0xFF; SECTOR])
    }
}

fn body(version: u16) -> Vec<u8> {
    (0..5000u32)
        .map(|i| (i.wrapping_mul(31) as u8) ^ version as u8)
        .collect()
}

fn record(version: u16, target: u32) -> ImageRecord {
    let body = body(version);
    ImageRecord {
        target,
        length: body.len() as u32,
        version: [0, version, 0],
        sha256: Sha256::digest(&body).into(),
    }
}

/// A device running version 1 from slot A, confirmed.
fn device() -> Sim {
    let mut f = Sim::new();
    f.write_image(Slot::A, 1).unwrap();
    select(&mut f, &LAYOUT, Slot::A).unwrap();
    choose(&mut f, &LAYOUT).unwrap();
    confirm(&mut f, &LAYOUT, Slot::A).unwrap();
    f
}

fn boot(f: &mut Sim) -> (u16, Reason) {
    let c = choose(f, &LAYOUT).expect("must always find something to start");
    assert_eq!(check_image(f, &LAYOUT, c.slot).unwrap(), Some(c.image));
    (c.image.version[1], c.reason)
}

#[test]
fn a_blank_device_has_nothing_to_start() {
    assert_eq!(choose(&mut Sim::new(), &LAYOUT), Err(Error::NothingToStart));
}

#[test]
fn an_image_starts_without_any_selection() {
    let mut f = Sim::new();
    f.write_image(Slot::B, 3).unwrap();
    assert_eq!(boot(&mut f), (3, Reason::Fallback));
}

#[test]
fn a_good_update_stays() {
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    assert_eq!(boot(&mut f), (2, Reason::Trial));
    confirm(&mut f, &LAYOUT, Slot::B).unwrap();
    confirm(&mut f, &LAYOUT, Slot::B).unwrap();
    for _ in 0..3 {
        assert_eq!(boot(&mut f), (2, Reason::Confirmed));
    }
}

#[test]
fn a_bad_update_goes_back_and_stays_back() {
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    assert_eq!(boot(&mut f), (2, Reason::Trial));
    for _ in 0..3 {
        assert_eq!(boot(&mut f), (1, Reason::Confirmed));
    }
    assert_eq!(confirm(&mut f, &LAYOUT, Slot::B), Err(Error::NotOnTrial));
}

#[test]
fn many_updates_in_a_row_with_every_third_one_bad() {
    let mut f = device();
    let mut running = (Slot::A, 1);
    for version in 2..40 {
        let slot = running.0.other();
        f.write_image(slot, version).unwrap();
        select(&mut f, &LAYOUT, slot).unwrap();
        assert_eq!(boot(&mut f), (version, Reason::Trial));
        if version % 3 != 0 {
            confirm(&mut f, &LAYOUT, slot).unwrap();
            running = (slot, version);
        }
        assert_eq!(boot(&mut f), (running.1, Reason::Confirmed));
    }
}

#[test]
fn a_confirmed_image_that_goes_bad_falls_back() {
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    boot(&mut f);
    confirm(&mut f, &LAYOUT, Slot::B).unwrap();
    f.data[LAYOUT.slot(Slot::B) as usize + 100] ^= 1;
    assert_eq!(boot(&mut f), (1, Reason::Confirmed));
}

#[test]
fn wrong_target_damage_and_bad_lengths_are_refused() {
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    let at = LAYOUT.image_record(Slot::B);
    let good = record(2, 7);
    let too_long = ImageRecord {
        length: LAYOUT.max_image() + 4,
        ..good
    };
    let uneven = ImageRecord {
        length: 4999,
        ..good
    };
    let empty = ImageRecord { length: 0, ..good };
    for bad in [record(2, 8), record(9, 7), too_long, uneven, empty] {
        f.erase_sector(at).unwrap();
        f.program(at, &bad.to_bytes()).unwrap();
        assert_eq!(select(&mut f, &LAYOUT, Slot::B), Err(Error::InvalidImage));
        assert_eq!(boot(&mut f), (1, Reason::Confirmed));
    }
}

/// The first word of a record is always the same, so a program could count it as its own last one
/// and still have the right hash.
#[test]
fn an_image_that_reaches_into_its_record_is_refused() {
    let one = Layout {
        slot_b: None,
        ..LAYOUT
    };
    for (extra, starts) in [(0, true), (4, false)] {
        let mut f = Sim::new();
        let length = LAYOUT.max_image() + extra;
        let mut whole = vec![1; LAYOUT.max_image() as usize];
        f.program(LAYOUT.slot_a, &whole).unwrap();
        whole.extend(&record(1, 7).to_bytes()[..extra as usize]);
        let image = ImageRecord {
            length,
            sha256: Sha256::digest(&whole).into(),
            ..record(1, 7)
        };
        f.program(LAYOUT.image_record(Slot::A), &image.to_bytes())
            .unwrap();
        for layout in [&LAYOUT, &one] {
            assert_eq!(choose(&mut f, layout).is_ok(), starts, "{extra}");
        }
    }
}

/// A whole update, starting from `f`: write, select, restart, confirm.
fn update(f: &mut Sim, slot: Slot, version: u16) -> Result<(), Error<PowerCut>> {
    f.write_image(slot, version)?;
    select(f, &LAYOUT, slot)?;
    let c = choose(f, &LAYOUT)?;
    assert_eq!(c.image.version[1], version);
    confirm(f, &LAYOUT, slot)
}

/// Cuts the power at every write and erase of an update, with four kinds of damage, then
/// at every write of the start that follows. Version 1 or 2 must always start.
#[test]
fn power_cuts_never_leave_the_device_without_a_valid_image() {
    // Start from both states of the selection sectors: one used, and both used.
    let mut second = device();
    update(&mut second, Slot::B, 1).unwrap();

    for (start, slot) in [(device(), Slot::B), (second, Slot::A)] {
        let mut cuts = 0;
        for at in 0.. {
            let mut finished = false;
            for damage in DAMAGE {
                let mut f = start.clone();
                f.left = Some((at, damage));
                finished = update(&mut f, slot, 2).is_ok();
                if finished {
                    break;
                }
                cuts += 1;
                for at_boot in 0..3 {
                    for damage in DAMAGE {
                        let mut g = f.clone();
                        g.left = Some((at_boot, damage));
                        let _ = choose(&mut g, &LAYOUT);
                        g.left = None;
                        for _ in 0..3 {
                            assert!(matches!(boot(&mut g).0, 1 | 2));
                        }
                        // Nothing confirms after the cut, so it must settle.
                        assert_eq!(boot(&mut g), boot(&mut g));
                    }
                }
            }
            if finished {
                break;
            }
        }
        // Erase 4 sectors, program 5 blocks and a record, erase and program the
        // selection, mark it tried, confirm it.
        assert_eq!(cuts, 14 * DAMAGE.len());
    }
}

/// The first start of a new device has nothing to go back to, so losing the power before
/// it confirms must not be the end.
#[test]
fn a_single_image_starts_again_until_it_confirms() {
    for cut in [None, Some(0)] {
        for damage in DAMAGE {
            let mut f = Sim::new();
            f.write_image(Slot::A, 1).unwrap();
            select(&mut f, &LAYOUT, Slot::A).unwrap();
            if let Some(at) = cut {
                f.left = Some((at, damage));
                assert!(choose(&mut f, &LAYOUT).is_err());
                f.left = None;
            }
            for _ in 0..4 {
                assert_eq!(boot(&mut f).0, 1);
            }
            confirm(&mut f, &LAYOUT, Slot::A).unwrap();
            assert_eq!(boot(&mut f), (1, Reason::Confirmed));
        }
    }
}

#[test]
fn a_refused_image_is_the_last_resort() {
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    assert_eq!(boot(&mut f), (2, Reason::Trial));
    assert_eq!(boot(&mut f), (1, Reason::Confirmed));
    f.data[LAYOUT.slot(Slot::A) as usize + 100] ^= 1;
    for _ in 0..3 {
        assert_eq!(boot(&mut f), (2, Reason::Fallback));
    }
}

/// Without slot B, an update writes over the only program. Whatever a power cut leaves, a mix of
/// both versions never starts, and writing again repairs it.
#[test]
fn with_one_slot_only_a_whole_image_starts() {
    let one = Layout {
        slot_b: None,
        ..LAYOUT
    };
    assert_eq!(choose(&mut Sim::new(), &one), Err(Error::NothingToStart));
    let mut old = Sim::new();
    old.write_image(Slot::A, 1).unwrap();
    // What was slot choice and slot B in another layout means nothing here.
    select(&mut old, &LAYOUT, Slot::A).unwrap();
    old.write_image(Slot::B, 9).unwrap();

    let (mut cuts, mut nothing) = (0, 0);
    let mut started = [0; 3];
    for at in 0.. {
        let mut finished = false;
        for damage in DAMAGE {
            let mut f = old.clone();
            f.left = Some((at, damage));
            finished = f.write_image(Slot::A, 2).is_ok();
            if finished {
                break;
            }
            cuts += 1;
            // A start changes nothing, so the power can go at any time during it.
            f.left = Some((0, Damage::Nothing));
            let before = f.data.clone();
            match choose(&mut f, &one) {
                Ok(c) => {
                    assert_eq!((c.slot, c.reason), (Slot::A, Reason::Fallback));
                    assert_eq!(check_image(&mut f, &one, Slot::A), Ok(Some(c.image)));
                    started[c.image.version[1] as usize] += 1;
                }
                Err(e) => {
                    assert_eq!(e, Error::NothingToStart);
                    nothing += 1;
                }
            }
            assert!(f.data == before);
            f.left = None;
            f.write_image(Slot::A, 3).unwrap();
            assert_eq!(choose(&mut f, &one).unwrap().image.version, [0, 3, 0]);
        }
        if finished {
            break;
        }
    }
    // The old version only if nothing was erased yet, and the new one only if its record is there.
    assert_eq!(started, [0, 1, 1]);
    assert_eq!(nothing, cuts - 2);

    let refused = Err(Error::NotOnTrial);
    assert_eq!(select(&mut old, &one, Slot::A), refused);
    assert_eq!(confirm(&mut old, &one, Slot::A), refused);
}
