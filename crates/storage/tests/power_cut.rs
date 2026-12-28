//! Long random work, compared with a simple list, with the power cut at every write and erase. In a
//! small region, and in the settings of each profile of the ESP32.

mod sim;

use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
};

use auris_chip_esp32::layout::{self, FlashLayout};
use auris_storage::*;
use sim::*;

const OWNERS: [u16; 2] = [1, 2];
const KINDS: [Kind; 2] = [Kind::Setting, Kind::Pairing];

/// Where the store is.
#[derive(Clone)]
struct Place {
    layout: Layout,
    new: Sim,
    /// In the data of `new`. Empty without a place for pairing keys.
    pairing: Range<usize>,
}

impl Place {
    fn small() -> Self {
        Self {
            layout: SMALL,
            new: Sim::small(),
            pairing: PAIRING,
        }
    }

    fn of(profile: &FlashLayout) -> Self {
        let (region, sector) = (profile.settings, profile.boot.sector_size);
        let size = region.size() as usize;
        // The last quarter, as docs/storage.md says.
        let pairing = if profile.name == "nano" { 0 } else { size / 4 };
        Self {
            layout: Layout::new(region, sector),
            new: Sim::around(region, sector as usize),
            pairing: START + size - pairing..START + size,
        }
    }

    fn open(&self, f: &mut Sim) -> Result<Storage, Error<PowerCut>> {
        Storage::open(f, &self.layout)
    }

    fn kinds(&self) -> &'static [Kind] {
        if self.pairing.is_empty() {
            &KINDS[..1]
        } else {
            &KINDS
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    pairing: bool,
    owner: u16,
    id: u16,
}

/// What must be in flash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Model {
    values: BTreeMap<Name, Vec<u8>>,
    versions: BTreeMap<(bool, u16), u16>,
}

#[derive(Clone, Debug)]
enum Step {
    Set(Name, Vec<u8>),
    Remove(Name),
    Clear(Kind),
    ClearOwner(Kind, u16),
    Migrate(Kind, u16),
}

type Outcome = Result<(), Error<PowerCut>>;

impl Model {
    fn version(&self, pairing: bool, owner: u16) -> u16 {
        *self.versions.get(&(pairing, owner)).unwrap_or(&1)
    }

    fn key(&self, name: Name) -> Key {
        key(name, self.version(name.pairing, name.owner))
    }

    fn after(&self, step: &Step) -> Self {
        let mut new = self.clone();
        match step {
            Step::Set(name, value) => {
                let version = self.version(name.pairing, name.owner);
                new.versions.insert((name.pairing, name.owner), version);
                new.values.insert(*name, value.clone());
            }
            Step::Remove(name) => {
                new.values.remove(name);
            }
            Step::Clear(kind) => {
                let pairing = *kind == Kind::Pairing;
                new.values.retain(|n, _| n.pairing != pairing);
                new.versions.retain(|n, _| n.0 != pairing);
            }
            Step::ClearOwner(kind, owner) => {
                let pairing = *kind == Kind::Pairing;
                new.values
                    .retain(|n, _| (n.pairing, n.owner) != (pairing, *owner));
                new.versions.remove(&(pairing, *owner));
            }
            Step::Migrate(kind, owner) => {
                let pairing = *kind == Kind::Pairing;
                if let Some(version) = new.versions.get_mut(&(pairing, *owner)) {
                    *version += 1;
                    for (name, value) in &mut new.values {
                        if (name.pairing, name.owner) == (pairing, *owner) {
                            value.reverse();
                        }
                    }
                    // As in `run`: number 0 is dropped.
                    new.values
                        .retain(|n, _| (n.pairing, n.owner, n.id) != (pairing, *owner, 0));
                    if !new
                        .values
                        .keys()
                        .any(|n| (n.pairing, n.owner) == (pairing, *owner))
                    {
                        new.versions.remove(&(pairing, *owner));
                    }
                }
            }
        }
        new
    }

    fn run(&self, storage: &mut Storage, f: &mut Sim, step: &Step) -> Outcome {
        match step {
            Step::Set(name, value) => storage.set(f, &self.key(*name), value),
            Step::Remove(name) => storage.remove(f, &self.key(*name)),
            Step::Clear(kind) => storage.clear(f, *kind),
            Step::ClearOwner(kind, owner) => storage.clear_owner(f, *kind, *owner),
            Step::Migrate(kind, owner) => {
                let pairing = *kind == Kind::Pairing;
                let from = self.version(pairing, *owner);
                let owners = [from, from + 1].map(|v| Owner::new(*owner, v));
                storage.migrate(f, *kind, owners[0], owners[1], |m| {
                    for id in 1..IDS {
                        let name = Name {
                            pairing,
                            owner: *owner,
                            id,
                        };
                        let mut buf = [0; MAX_VALUE];
                        if let Some(value) = m.get(&key(name, from), &mut buf)? {
                            let new: Vec<u8> = value.iter().rev().copied().collect();
                            m.set(&key(name, from + 1), &new)?;
                        }
                    }
                    Ok(())
                })
            }
        }
    }
}

const IDS: u16 = 5;

fn key(name: Name, version: u16) -> Key {
    let owner = Owner::new(name.owner, version);
    if name.pairing {
        Key::pairing(owner, name.id, 40)
    } else {
        Key::setting(owner, name.id, 40)
    }
}

/// Reads everything through the public functions.
fn contents(place: &Place, storage: &Storage, f: &mut Sim) -> Model {
    let mut model = Model::default();
    for &kind in place.kinds() {
        let pairing = kind == Kind::Pairing;
        assert!(!storage.was_damaged(kind), "a cut is not damage");
        for owner in OWNERS {
            let version = storage.version(f, kind, owner).unwrap();
            if let Some(version) = version {
                model.versions.insert((pairing, owner), version);
            }
            for id in 0..IDS {
                let name = Name { pairing, owner, id };
                let mut buf = [0; MAX_VALUE];
                let key = key(name, version.unwrap_or(1));
                if let Some(value) = storage.get(f, &key, &mut buf).unwrap() {
                    model.values.insert(name, value.to_vec());
                }
            }
        }
    }
    model
}

/// Values may be longer than what is compared here: any 8 bytes of a key give it away.
const PART: usize = 8;

fn parts(value: &[u8]) -> impl Iterator<Item = &[u8]> {
    value.windows(PART)
}

/// Nothing of a pairing key that was replaced or removed may be left in flash.
fn no_old_secrets(place: &Place, f: &Sim, model: &Model, secrets: &HashSet<Vec<u8>>) {
    let live: HashSet<&[u8]> = model
        .values
        .iter()
        .filter(|(n, _)| n.pairing)
        .flat_map(|(_, v)| parts(v))
        .collect();
    for part in f.data[place.pairing.clone()].windows(PART) {
        assert!(
            !secrets.contains(part) || live.contains(part),
            "an old pairing key is still in flash"
        );
    }
}

fn step(rng: &mut Rng, pairing: bool) -> Step {
    let name = Name {
        pairing: rng.below(3) == 0 && pairing,
        owner: OWNERS[rng.below(2)],
        id: rng.below(IDS.into()) as u16,
    };
    let kind = KINDS[usize::from(name.pairing)];
    match rng.below(100) {
        0..2 => Step::Clear(kind),
        2..5 => Step::ClearOwner(kind, name.owner),
        5..9 => Step::Migrate(kind, name.owner),
        9..25 => Step::Remove(name),
        _ => {
            let length = [0, 1, 4, 16, 17, 33, 40][rng.below(7)];
            // Values that look like erased flash are allowed too.
            let value = if !name.pairing && rng.below(8) == 0 {
                vec![0xFF; length]
            } else {
                rng.bytes(length)
            };
            Step::Set(name, value)
        }
    }
}

fn damages(rng: &mut Rng) -> [Damage; 6] {
    [
        Damage::Nothing,
        Damage::Half,
        Damage::Scrambled(rng.next()),
        Damage::Nearly(rng.next()),
        Damage::Barely(rng.next()),
        Damage::All,
    ]
}

/// After each cut, the store holds what it held before the step or after it. Now and then the
/// work goes on from there, so what cuts leave behind adds up.
///
/// In a profile, it cuts only one of 5 steps and every rewrite of a full bank. The banks there
/// take hundreds of changes, so now and then one is filled up.
fn cuts_during_work(place: &Place, steps: usize) -> Counts {
    let small = place.layout == SMALL;
    let mut rng = Rng(2026);
    let mut f = place.new.clone();
    let mut storage = place.open(&mut f).unwrap();
    let mut model = Model::default();
    let mut secrets = HashSet::new();
    let mut counts = Counts::default();

    for number in 0..steps {
        if !small && number % 10 == 0 {
            fill_up(&mut storage, &mut f, &mut model);
            storage = place.open(&mut f).unwrap();
        }
        let step = step(&mut rng, !place.pairing.is_empty());
        let next = model.after(&step);
        for (_, value) in next.values.iter().filter(|(n, _)| n.pairing) {
            secrets.extend(parts(value).map(<[u8]>::to_vec));
        }

        let mut whole = f.clone();
        whole.operations = 0;
        whole.erases.fill(0);
        match model.run(&mut storage, &mut whole, &step) {
            Ok(()) => {}
            Err(Error::Full) => {
                counts.full += 1;
                f = whole;
                assert_eq!(contents(place, &storage, &mut f), model);
                continue;
            }
            Err(e) => panic!("{step:?}: {e:?}"),
        }

        let was_full = matches!(&step, Step::Set(name, _) | Step::Remove(name) if !name.pairing)
            && whole.erases.iter().any(|&n| n > 0);
        counts.rewrites += usize::from(was_full);
        if !was_full && !small && number % 5 != 0 {
            (f, model) = (whole, next);
            continue;
        }

        let go_on_from = rng.below(4 * whole.operations + 1);
        let mut resumed = None;
        for at in 0..whole.operations {
            let chosen = rng.below(6);
            for (n, damage) in damages(&mut rng).into_iter().enumerate() {
                let mut cut = f.clone();
                let mut before = place.open(&mut cut).unwrap();
                cut.left = Some((at, damage));
                let result = model.run(&mut before, &mut cut, &step);
                assert_eq!(result, Err(Error::Flash(PowerCut)));
                counts.cuts += 1;

                // The power goes again while the next start repairs it.
                for at in 0.. {
                    let mut again = cut.clone();
                    again.left = Some((at, damages(&mut rng)[rng.clone().below(6)]));
                    if place.open(&mut again).is_ok() {
                        break;
                    }
                    again.left = None;
                    let found = place.open(&mut again).unwrap();
                    let found = contents(place, &found, &mut again);
                    assert!(found == model || partly(&found, &model, &next));
                    counts.cuts += 1;
                }

                cut.left = None;
                let opened = place.open(&mut cut).unwrap();
                let found = contents(place, &opened, &mut cut);
                assert!(!KINDS.iter().any(|&kind| opened.has_lost(kind)));
                assert!(
                    found == model || partly(&found, &model, &next),
                    "{step:?} cut at {at} with {damage:?}: {found:?}"
                );
                counts.old += usize::from(found == model);
                counts.new += usize::from(found == next);
                assert!(cut.neighbours_are_untouched());
                no_old_secrets(place, &cut, &found, &secrets);

                // It must work as before.
                let mut after = found.clone();
                let mut opened = opened;
                if n == chosen {
                    let repeat = after.after(&step);
                    match after.run(&mut opened, &mut cut, &step) {
                        Ok(()) => after = repeat,
                        Err(Error::Full) => {}
                        Err(e) => panic!("{e:?}"),
                    }
                    assert_eq!(contents(place, &opened, &mut cut), after);
                    if at == go_on_from {
                        resumed = Some((cut, after));
                    }
                }
            }
        }

        (f, model) = resumed.unwrap_or((whole, next));
        storage = place.open(&mut f).unwrap();
        assert_eq!(contents(place, &storage, &mut f), model);
        no_old_secrets(place, &f, &model, &secrets);
    }
    println!("{counts:?}");
    counts
}

/// Changes one setting until the next change has to rewrite the bank.
fn fill_up(storage: &mut Storage, f: &mut Sim, model: &mut Model) {
    let name = Name {
        pairing: false,
        owner: OWNERS[0],
        id: 0,
    };
    for n in 0..2000u32 {
        let step = Step::Set(name, n.to_le_bytes().to_vec());
        let mut next = f.clone();
        next.erases.fill(0);
        let done = model.run(storage, &mut next, &step);
        if next.erases.iter().any(|&n| n > 0) {
            // As if this change had not come.
            break;
        }
        done.unwrap();
        (*f, *model) = (next, model.after(&step));
    }
}

#[derive(Debug, Default)]
struct Counts {
    cuts: usize,
    /// How often the state before the step was found, and how often the one after it.
    old: usize,
    new: usize,
    /// How often there was no room.
    full: usize,
    /// How often a bank was full, so that a change had to rewrite it.
    rewrites: usize,
}

#[test]
fn a_cut_leaves_the_old_or_the_new_state() {
    // For a longer run: STEPS=3000 cargo test --release -p auris-storage
    let steps = std::env::var("STEPS").map_or(200, |n| n.parse().unwrap());
    let counts = cuts_during_work(&Place::small(), steps);
    assert!(counts.old > 1000 && counts.new > 1000 && counts.full > 0);
}

fn cuts_in(profile: &FlashLayout, steps: usize) {
    let counts = cuts_during_work(&Place::of(profile), steps);
    assert!(counts.old > 1000 && counts.new > 100 && counts.rewrites > 5);
}

#[test]
fn a_cut_in_the_settings_of_micro() {
    cuts_in(&layout::MICRO, 100);
}

#[test]
fn a_cut_in_the_settings_of_lite_1m() {
    cuts_in(&layout::LITE_1M, 100);
}

#[test]
fn a_cut_in_the_settings_of_lite_512k() {
    cuts_in(&layout::LITE_512K, 100);
}

#[test]
fn a_cut_in_the_settings_of_nano() {
    cuts_in(&layout::NANO, 100);
}

/// The new state, or only the version of an owner that had nothing before. No value shows then.
fn partly(found: &Model, old: &Model, new: &Model) -> bool {
    found == new || (found.values == old.values && found.versions == new.versions)
}

/// The first start of a device, cut anywhere, twice.
#[test]
fn a_new_region_is_prepared_despite_cuts() {
    prepared_despite_cuts(&Place::small());
    for profile in &layout::ALL {
        prepared_despite_cuts(&Place::of(profile));
    }
}

fn prepared_despite_cuts(place: &Place) {
    let mut rng = Rng(7);
    for noise in [false, true] {
        let mut start = place.new.clone();
        if noise {
            let region = START..start.data.len() - start.sector;
            let bytes = rng.bytes(region.len());
            start.data[region].copy_from_slice(&bytes);
        }
        for at in 0.. {
            let mut opened = false;
            for damage in damages(&mut rng) {
                let mut f = start.clone();
                f.left = Some((at, damage));
                opened = place.open(&mut f).is_ok();
                for again in 0.. {
                    let mut g = f.clone();
                    g.left = Some((again, damages(&mut rng)[again % 6]));
                    let done = place.open(&mut g).is_ok();
                    g.left = None;
                    let storage = place.open(&mut g).unwrap();
                    assert_eq!(contents(place, &storage, &mut g), Model::default());
                    // What was there before is gone, and that stays known.
                    for &kind in place.kinds() {
                        assert_eq!(storage.has_lost(kind), noise);
                    }
                    if done {
                        break;
                    }
                }
            }
            if opened {
                break;
            }
        }
    }
}
