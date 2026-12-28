//! The power goes at every write and erase of everything that changes flash, and again while the next
//! start repairs what is left. In each profile with a radio, with free flash and with flash that
//! the program has filled.

mod common;

use auris_chip_esp32::layout::{self, FlashLayout};
use auris_pairing::*;
use common::{
    sim::{Damage, Rng},
    *,
};

/// What a device holds. A count that was never written is 0.
#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    phones: Vec<(u8, Role)>,
    name: Option<String>,
    product: Option<u8>,
    count: u8,
}

fn state(d: &mut Device) -> State {
    State {
        phones: d.phones(),
        name: d.name(),
        product: d.product(),
        count: d.count().unwrap_or(0),
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Wrong,
    /// A right code.
    Right(u8),
    /// The app of the first one, a user, was installed again, and is now the second.
    Again(u8, u8),
    Name(&'static str),
    ForgetOthers(u8),
    Reset,
}

/// How far a step got before the power went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Nothing,
    /// The device looks at the share now, and its answer tells the phone whether the code is right.
    Answer,
    /// The phone was told its role, or the owner that it is done.
    Done,
}

fn run(d: &mut Device, step: Step) -> Shown {
    let known = match step {
        Step::Again(old, _) => Some(id(old)),
        _ => None,
    };
    match step {
        Step::Wrong | Step::Right(_) | Step::Again(..) => {
            d.now += LONGEST_WAIT_MS;
            d.pairing.button(d.now);
            let (Step::Right(n) | Step::Again(_, n)) = step else {
                if d.start(1, 1).is_err() {
                    return Shown::Nothing;
                }
                d.fail(1);
                return Shown::Answer;
            };
            if d.start_as(1, known, n).is_err() {
                return Shown::Nothing;
            }
            match d.finish(1, n) {
                Ok(_) => Shown::Done,
                Err(_) => Shown::Answer,
            }
        }
        Step::Name(name) => done(d.set_name(name).is_ok()),
        Step::ForgetOthers(owner) => done(d.forget_others(&id(owner)).is_ok()),
        Step::Reset => done(d.reset().is_ok()),
    }
}

fn done(yes: bool) -> Shown {
    if yes { Shown::Done } else { Shown::Nothing }
}

/// What the next start may find, from nothing done to everything. With `Shown::Answer`, the first is
/// not allowed, and with `Shown::Done` only what `last` says.
fn allowed(before: &State, step: Step) -> Vec<State> {
    let mut all = vec![before.clone()];
    let mut next = before.clone();
    let mut then = |next: &State| all.push(next.clone());
    match step {
        Step::Wrong => {
            next.count += 1;
            then(&next);
        }
        Step::Right(n) | Step::Again(_, n) => {
            next.count += 1;
            then(&next);
            if let Step::Again(old, _) = step {
                next.phones.iter_mut().find(|p| p.0 == old).unwrap().0 = n;
            } else {
                let first = next.phones.is_empty();
                next.phones
                    .push((n, if first { Role::Owner } else { Role::User }));
            }
            then(&next);
            next.count = 0;
            then(&next);
        }
        Step::Name(name) => {
            next.name = Some(name.into());
            then(&next);
        }
        Step::ForgetOthers(owner) => {
            while let Some(other) = next.phones.iter().position(|p| p.0 != owner) {
                next.phones.remove(other);
                then(&next);
            }
        }
        Step::Reset => {
            (next.phones, next.name, next.product) = (vec![], None, None);
            then(&next);
        }
    }
    all
}

/// Which of those are left after the phone saw this much.
fn after(shown: Shown, step: Step, all: &[State]) -> &[State] {
    match (shown, step) {
        (Shown::Nothing, _) => all,
        // Never the try given back. This is what a phone could use to try all codes.
        (Shown::Answer, _) => &all[1..],
        // The phone is there. Only its count may not be 0 yet.
        (Shown::Done, Step::Right(_) | Step::Again(..)) => &all[2..],
        (Shown::Done, _) => &all[all.len() - 1..],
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

/// A rewrite of full settings copies hundreds of values, one like the other. So the usual run takes the
/// first and last writes and one of 16 between them. For all of them, which takes about 6 minutes:
/// EVERY=1 cargo test -p auris-pairing --test power_cut
fn chosen_cut(at: usize, end: usize) -> bool {
    let every = std::env::var("EVERY").map_or(16, |n| n.parse().unwrap());
    at < 12 || at + 24 >= end || at.is_multiple_of(every)
}

#[derive(Debug, Default)]
struct Counts {
    cuts: usize,
    /// Cuts of a repair.
    again: usize,
    /// Steps that erased a part of the settings.
    rewrites: usize,
}

fn cuts(d: &Device, step: Step, rng: &mut Rng, counts: &mut Counts) {
    let mut whole = d.with(d.flash.clone());
    let all = allowed(&state(&mut whole), step);
    whole.flash.operations = 0;
    whole.flash.erases.fill(0);
    assert_eq!(run(&mut whole, step), Shown::Done.min_for(step));
    assert_eq!(state(&mut whole), *all.last().unwrap(), "{step:?}");
    let settings = whole.settings();
    let sectors = settings.start / 0x1000..settings.end / 0x1000;
    counts.rewrites += usize::from(whole.flash.erases[sectors].iter().any(|&n| n > 0));

    let end = whole.flash.operations;
    for at in (0..end).filter(|&at| chosen_cut(at, end)) {
        let chosen = rng.below(6);
        for (n, damage) in damages(rng).into_iter().enumerate() {
            let mut cut = d.with(d.flash.clone());
            cut.flash.left = Some((at, damage));
            let shown = run(&mut cut, step);
            let allowed = after(shown, step, &all);
            counts.cuts += 1;
            let check = |mut flash: sim::Sim| {
                flash.left = None;
                // The start that finishes a reset is part of this.
                let mut next = d.with(flash);
                let found = state(&mut next);
                assert!(
                    allowed.contains(&found),
                    "{step:?} cut at {at} with {damage:?} after {shown:?}: {found:?}"
                );
                assert!(next.flash.neighbours_are_untouched());
                // Pairing goes on, so the cut was not taken for damage.
                next.now += LONGEST_WAIT_MS;
                next.pairing.button(next.now);
                let full = found.phones.len() == PHONES;
                let expected = if full {
                    Err(Refusal::NotAllowed)
                } else {
                    Ok(())
                };
                assert_eq!(next.check(), expected);
            };
            if n == chosen {
                for again in 0.. {
                    let mut flash = cut.flash.clone();
                    flash.left = Some((again, damages(rng)[rng.clone().below(6)]));
                    match d.try_restart(flash) {
                        Ok(_) => break,
                        Err((_, flash)) if chosen_cut(again, usize::MAX) => check(*flash),
                        Err(_) => {}
                    }
                    counts.again += 1;
                }
            }
            check(cut.flash);
        }
    }
}

impl Shown {
    /// What a whole step ends with.
    fn min_for(self, step: Step) -> Self {
        match step {
            Step::Wrong => Shown::Answer,
            _ => self,
        }
    }
}

const STEPS: [Step; 16] = [
    Step::Wrong,
    Step::Right(1),
    Step::Wrong,
    Step::Wrong,
    Step::Right(2),
    Step::Name("kitchen"),
    Step::Right(3),
    Step::Again(2, 5),
    Step::Again(3, 6),
    Step::Right(4),
    Step::ForgetOthers(1),
    Step::Name("hall"),
    Step::Right(7),
    Step::Wrong,
    Step::Reset,
    Step::Right(8),
];

fn cuts_in(profile: &FlashLayout, full: bool) {
    let mut rng = Rng(2026);
    let mut counts = Counts::default();
    let mut d = Device::new(profile);
    d.storage.set(&mut d.flash, &PRODUCT, &[7]).unwrap();
    if full {
        d.fill(256);
    }
    for step in STEPS {
        if full {
            until_the_next_change_rewrites(&mut d);
        }
        cuts(&d, step, &mut rng, &mut counts);
        run(&mut d, step);
        d.restart();
    }
    println!("{} {full}: {counts:?}", profile.name);
    assert!(counts.cuts > 1000 && counts.again > 100);
    assert_eq!(counts.rewrites >= STEPS.len() - 1, full, "{counts:?}");
}

/// Changes another value until the settings have no room behind their last record.
fn until_the_next_change_rewrites(d: &mut Device) {
    for n in 0u64.. {
        let mut next = d.with(d.flash.clone());
        next.flash.erases.fill(0);
        let value = n.to_le_bytes();
        next.storage.set(&mut next.flash, &EPOCH, &value).unwrap();
        if next.flash.erases.iter().any(|&n| n > 0) {
            return;
        }
        *d = next;
    }
}

#[test]
fn cuts_in_micro() {
    cuts_in(&layout::MICRO, false);
}

#[test]
fn cuts_in_lite_1m() {
    cuts_in(&layout::LITE_1M, false);
}

#[test]
fn cuts_in_lite_512k() {
    cuts_in(&layout::LITE_512K, false);
}

#[test]
fn cuts_in_full_micro() {
    cuts_in(&layout::MICRO, true);
}

#[test]
fn cuts_in_full_lite_1m() {
    cuts_in(&layout::LITE_1M, true);
}

#[test]
fn cuts_in_full_lite_512k() {
    cuts_in(&layout::LITE_512K, true);
}

/// The attack that counting first is for: always take the power away once the answer is there.
#[test]
fn twenty_cuts_right_after_the_answer_count_twenty_tries() {
    for mut d in devices() {
        for tries in 1..=20 {
            d.now += LONGEST_WAIT_MS;
            d.pairing.button(d.now);
            d.start(1, 1).unwrap();
            // The answer goes out now, and the power with it.
            app::answer(&mut d.pairing, 1, d.now).unwrap();
            d.restart();
            assert_eq!(d.count(), Some(tries));
        }
        d.pairing.button(d.now);
        let wait_ms = LONGEST_WAIT_MS as u32;
        assert_eq!(d.check(), Err(Refusal::Blocked { wait_ms }));
    }
}
