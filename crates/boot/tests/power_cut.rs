//! Runs updates against simulated flash and cuts the power at every operation.

mod sim;

use auris_boot::*;
use sha2::{Digest, Sha256};
use sim::{DAMAGE, Damage, PowerCut, SECTOR, Sim};

const FLASH: usize = 0xA000;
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

/// Writes images as a cable would.
trait WriteImage {
    fn write_image(&mut self, slot: Slot, version: u16) -> Result<(), Error<PowerCut>>;
}

impl WriteImage for Sim {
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
    let mut f = Sim::new(FLASH);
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
    assert_eq!(
        choose(&mut Sim::new(FLASH), &LAYOUT),
        Err(Error::NothingToStart)
    );
}

#[test]
fn an_image_starts_without_any_selection() {
    let mut f = Sim::new(FLASH);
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
fn the_state_of_the_trial_is_known() {
    let state = |f: &mut Sim, slot| {
        let trial = on_trial(f, &LAYOUT, slot).unwrap();
        (trial, is_confirmed(f, &LAYOUT, slot).unwrap())
    };
    let mut f = Sim::new(FLASH);
    f.write_image(Slot::A, 1).unwrap();
    assert_eq!(state(&mut f, Slot::A), (false, true), "from the cable");
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    boot(&mut f);
    assert_eq!(state(&mut f, Slot::B), (true, false), "on trial");
    assert_eq!(state(&mut f, Slot::A), (false, false), "the other one");
    let mut good = f.clone();
    confirm(&mut good, &LAYOUT, Slot::B).unwrap();
    assert_eq!(state(&mut good, Slot::B), (false, true), "confirmed");
    assert_eq!(boot(&mut f).0, 1);
    assert_eq!(state(&mut f, Slot::A), (false, true), "back again");
    assert_eq!(state(&mut f, Slot::B), (false, false), "refused");
    // One after the other did not confirm, so A starts only because nothing is better.
    let mut f = Sim::new(FLASH);
    for (slot, version) in [(Slot::A, 1), (Slot::B, 2)] {
        f.write_image(Slot::A, 1).unwrap();
        f.write_image(Slot::B, 2).unwrap();
        select(&mut f, &LAYOUT, slot).unwrap();
        assert_eq!(boot(&mut f), (version, Reason::Trial));
        assert_eq!(boot(&mut f), (3 - version, Reason::Fallback));
    }
    assert_eq!(state(&mut f, Slot::A), (false, false), "all refused");
    // Both slots were damaged, and a recovery wrote slot A. The choice still names B.
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    boot(&mut f);
    confirm(&mut f, &LAYOUT, Slot::B).unwrap();
    f.data[LAYOUT.slot(Slot::B) as usize] ^= 1;
    f.write_image(Slot::A, 3).unwrap();
    assert_eq!(boot(&mut f).0, 3);
    assert_eq!(state(&mut f, Slot::A), (false, true), "recovered");
    let one = Layout {
        slot_b: None,
        ..LAYOUT
    };
    assert_eq!(on_trial(&mut f, &one, Slot::A), Ok(false));
    assert_eq!(is_confirmed(&mut f, &one, Slot::A), Ok(true));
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
        let mut f = Sim::new(FLASH);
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
            let mut f = Sim::new(FLASH);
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

/// States with version 1 running in slot A, although nothing confirms it as the newest choice.
fn unsettled() -> Vec<Sim> {
    let mut from_cable = Sim::new(FLASH);
    from_cable.write_image(Slot::A, 1).unwrap();

    // Slot B was confirmed last, and then its image went bad.
    let mut damaged = device();
    update(&mut damaged, Slot::B, 2).unwrap();
    damaged.data[LAYOUT.slot(Slot::B) as usize] ^= 1;

    // Slot B was selected, but not started yet.
    let mut selected = device();
    selected.write_image(Slot::B, 2).unwrap();
    select(&mut selected, &LAYOUT, Slot::B).unwrap();

    vec![from_cable, damaged, selected]
}

#[test]
fn a_kept_slot_starts_again_whatever_is_in_the_other_one() {
    for start in unsettled() {
        for at in 0.. {
            let mut finished = false;
            for damage in DAMAGE {
                let mut f = start.clone();
                f.left = Some((at, damage));
                finished = keep(&mut f, &LAYOUT, Slot::A).is_ok();
                f.left = None;
                if !finished {
                    // A cut leaves the old choice or the new one.
                    boot(&mut f);
                    continue;
                }
                // Keeping it again writes nothing.
                f.log.clear();
                keep(&mut f, &LAYOUT, Slot::A).unwrap();
                assert!(f.log.is_empty());
                f.write_image(Slot::B, 3).unwrap();
                assert_eq!(boot(&mut f), (1, Reason::Confirmed));
                break;
            }
            if finished {
                assert_eq!(at, 3);
                break;
            }
        }
    }
}

#[test]
fn a_slot_on_trial_cannot_be_kept() {
    let mut f = device();
    f.write_image(Slot::B, 2).unwrap();
    select(&mut f, &LAYOUT, Slot::B).unwrap();
    assert_eq!(boot(&mut f), (2, Reason::Trial));
    f.log.clear();
    assert_eq!(keep(&mut f, &LAYOUT, Slot::B), Err(Error::NotConfirmed));
    assert!(f.log.is_empty());
}

/// Flash that loses the first word of each write, without an error.
struct Worn(Sim);

impl Flash for Worn {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        self.0.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        self.0.program(offset + 4, &data[4..])
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        self.0.erase_sector(offset)
    }
}

#[test]
fn a_lost_write_of_the_selection_is_noticed() {
    let mut f = Sim::new(FLASH);
    f.write_image(Slot::A, 1).unwrap();
    let mut f = Worn(f);
    assert_eq!(keep(&mut f, &LAYOUT, Slot::A), Err(Error::WriteFailed));
    assert_eq!(select(&mut f, &LAYOUT, Slot::A), Err(Error::WriteFailed));
    assert_eq!(boot(&mut f.0), (1, Reason::Fallback));
}

/// Without slot B, an update writes over the only program. Whatever a power cut leaves, a mix of
/// both versions never starts, and writing again repairs it.
#[test]
fn with_one_slot_only_a_whole_image_starts() {
    let one = Layout {
        slot_b: None,
        ..LAYOUT
    };
    assert_eq!(
        choose(&mut Sim::new(FLASH), &one),
        Err(Error::NothingToStart)
    );
    let mut old = Sim::new(FLASH);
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

    // None of these changes flash.
    let refused = Err(Error::NotOnTrial);
    let writes = old.log.clone();
    assert_eq!(select(&mut old, &one, Slot::A), refused);
    assert_eq!(confirm(&mut old, &one, Slot::A), refused);
    assert_eq!(keep(&mut old, &one, Slot::A), refused);
    assert!(old.log == writes);
}
