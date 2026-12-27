//! Long random work, compared with a simple list, with the power cut at every write and erase.

mod sim;

use std::collections::{BTreeMap, HashSet};

use auris_storage::*;
use sim::*;

const OWNERS: [u16; 2] = [1, 2];
const KINDS: [Kind; 2] = [Kind::Setting, Kind::Pairing];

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
fn contents(storage: &Storage, f: &mut Sim) -> Model {
    let mut model = Model::default();
    for kind in KINDS {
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
fn no_old_secrets(f: &Sim, model: &Model, secrets: &HashSet<Vec<u8>>) {
    let live: HashSet<&[u8]> = model
        .values
        .iter()
        .filter(|(n, _)| n.pairing)
        .flat_map(|(_, v)| parts(v))
        .collect();
    for part in f.data[PAIRING].windows(PART) {
        assert!(
            !secrets.contains(part) || live.contains(part),
            "an old pairing key is still in flash"
        );
    }
}

fn step(rng: &mut Rng) -> Step {
    let name = Name {
        pairing: rng.below(3) == 0,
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
#[test]
fn a_cut_leaves_the_old_or_the_new_state() {
    let mut rng = Rng(2026);
    let mut f = Sim::small();
    let mut storage = Storage::open(&mut f, &SMALL).unwrap();
    let mut model = Model::default();
    let mut secrets = HashSet::new();
    let (mut cuts, mut full, mut kept_old, mut kept_new) = (0, 0, 0, 0);

    // For a longer run: STEPS=3000 cargo test --release -p auris-storage
    let steps = std::env::var("STEPS").map_or(200, |n| n.parse().unwrap());
    for _ in 0..steps {
        let step = step(&mut rng);
        let next = model.after(&step);
        for (_, value) in next.values.iter().filter(|(n, _)| n.pairing) {
            secrets.extend(parts(value).map(<[u8]>::to_vec));
        }

        let mut whole = f.clone();
        whole.operations = 0;
        match model.run(&mut storage, &mut whole, &step) {
            Ok(()) => {}
            Err(Error::Full) => {
                full += 1;
                f = whole;
                assert_eq!(contents(&storage, &mut f), model);
                continue;
            }
            Err(e) => panic!("{step:?}: {e:?}"),
        }

        let go_on_from = rng.below(4 * whole.operations + 1);
        let mut resumed = None;
        for at in 0..whole.operations {
            let chosen = rng.below(6);
            for (n, damage) in damages(&mut rng).into_iter().enumerate() {
                let mut cut = f.clone();
                let mut before = Storage::open(&mut cut, &SMALL).unwrap();
                cut.left = Some((at, damage));
                let result = model.run(&mut before, &mut cut, &step);
                assert_eq!(result, Err(Error::Flash(PowerCut)));
                cuts += 1;

                // The power goes again while the next start repairs it.
                for at in 0.. {
                    let mut again = cut.clone();
                    again.left = Some((at, damages(&mut rng)[rng.clone().below(6)]));
                    if Storage::open(&mut again, &SMALL).is_ok() {
                        break;
                    }
                    again.left = None;
                    let found = Storage::open(&mut again, &SMALL).unwrap();
                    let found = contents(&found, &mut again);
                    assert!(found == model || partly(&found, &model, &next));
                    cuts += 1;
                }

                cut.left = None;
                let opened = Storage::open(&mut cut, &SMALL).unwrap();
                let found = contents(&opened, &mut cut);
                assert!(
                    found == model || partly(&found, &model, &next),
                    "{step:?} cut at {at} with {damage:?}: {found:?}"
                );
                kept_old += usize::from(found == model);
                kept_new += usize::from(found == next);
                assert!(cut.neighbours_are_untouched());
                no_old_secrets(&cut, &found, &secrets);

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
                    assert_eq!(contents(&opened, &mut cut), after);
                    if at == go_on_from {
                        resumed = Some((cut, after));
                    }
                }
            }
        }

        (f, model) = resumed.unwrap_or((whole, next));
        storage = Storage::open(&mut f, &SMALL).unwrap();
        assert_eq!(contents(&storage, &mut f), model);
        no_old_secrets(&f, &model, &secrets);
    }
    println!("{cuts} cuts, {kept_old} old, {kept_new} new, {full} times full");
    assert!(kept_old > 1000 && kept_new > 1000 && full > 0);
}

/// The new state, or only the version of an owner that had nothing before. No value shows then.
fn partly(found: &Model, old: &Model, new: &Model) -> bool {
    found == new || (found.values == old.values && found.versions == new.versions)
}

/// The first start of a device, cut anywhere, twice.
#[test]
fn a_new_region_is_prepared_despite_cuts() {
    let mut rng = Rng(7);
    for noise in [false, true] {
        let mut start = Sim::small();
        if noise {
            let bytes = rng.bytes(6 * SECTOR);
            start.data[START..START + 6 * SECTOR].copy_from_slice(&bytes);
        }
        for at in 0.. {
            let mut opened = false;
            for damage in damages(&mut rng) {
                let mut f = start.clone();
                f.left = Some((at, damage));
                opened = Storage::open(&mut f, &SMALL).is_ok();
                for again in 0.. {
                    let mut g = f.clone();
                    g.left = Some((again, damages(&mut rng)[again % 6]));
                    let done = Storage::open(&mut g, &SMALL).is_ok();
                    g.left = None;
                    let storage = Storage::open(&mut g, &SMALL).unwrap();
                    assert_eq!(contents(&storage, &mut g), Model::default());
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
