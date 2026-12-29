use std::{string::String, vec::Vec};

use auris_sleep::Rate;

use super::{BERLIN, Random, utc};
use crate::{Change, Clock, Jump, LEN, Moment, Reading, Refused, Source, State, Utc, Zone, show};

const SECOND: u64 = 1_000_000;
const HOUR: u64 = 3600 * SECOND;
const DAY: u64 = 24 * HOUR;
const RATE: Rate = Rate::nominal(150_000);
const START: Utc = Utc::from_millis(1_800_000_000_123);

const WINS: [Source; 3] = [Source::Computer, Source::Phone, Source::Network];
const LOSES: [Source; 2] = [Source::ClockPart, Source::Program];

/// A device in a world that knows the true time.
struct World {
    clock: Clock,
    /// Microseconds since [`START`].
    truth: u64,
    /// Of the present start.
    moment: Moment,
    /// The parts of a microsecond that the clocks have not shown yet, for each.
    ticks: u64,
    /// How fast they run, in millionths. 1,000,000 is right.
    crystal: u64,
    slow: u64,
}

impl World {
    /// `crystal` and `slow` are how much too fast the clocks run, in millionths.
    fn new(crystal: i64, slow: i64) -> Self {
        Self {
            clock: Clock::UNKNOWN,
            truth: 0,
            moment: Moment::default(),
            ticks: 12_345,
            crystal: 1_000_000u64.strict_add_signed(crystal),
            slow: 1_000_000u64.strict_add_signed(slow),
        }
    }

    fn true_time(&self) -> Utc {
        Utc::from_millis(START.as_millis() + self.truth / 1000)
    }

    fn awake(&mut self, us: u64) {
        self.truth += us;
        self.moment.since_start += (us as u128 * self.crystal as u128 / 1_000_000) as u64;
        self.ticks += (us as u128 * self.slow as u128 * 15 / 100_000_000) as u64;
    }

    fn light_sleep(&mut self, us: u64) {
        self.truth += us;
        let shown = (us as u128 * self.slow as u128 / 1_000_000) as u64;
        self.moment.since_start += shown;
        self.moment.slept += shown;
        self.ticks += (us as u128 * self.slow as u128 * 15 / 100_000_000) as u64;
    }

    /// Deep sleep, or a restart if it takes no time.
    fn deep_sleep(&mut self, us: u64) {
        let kept = self.clock.keep(self.moment, self.ticks, RATE);
        self.truth += us;
        self.ticks += (us as u128 * self.slow as u128 * 15 / 100_000_000) as u64;
        self.moment = Moment {
            since_start: 200,
            slept: 0,
        };
        self.clock = kept.map_or(Clock::UNKNOWN, |kept| {
            Clock::resume(&kept, self.moment, self.ticks, Some(RATE))
        });
    }

    /// `wrong` is how far off it is, in milliseconds.
    fn offer(&mut self, source: Source, wrong: i64, within_ms: u32) -> Result<Change, Refused> {
        let utc = self.true_time().as_millis().strict_add_signed(wrong);
        let reading = Reading {
            utc: Utc::from_millis(utc),
            taken: self.moment.since_start,
            within_ms,
            source,
        };
        self.clock.offer(reading, self.moment)
    }

    /// How far the clock is ahead of the truth, in milliseconds.
    fn off(&self) -> i64 {
        let now = self.clock.now(self.moment).unwrap().as_millis();
        now as i64 - self.true_time().as_millis() as i64
    }

    fn within(&self) -> u64 {
        self.state().within_ms
    }

    fn state(&self) -> State {
        self.clock.state(self.moment).unwrap()
    }
}

#[test]
fn nobody_knows_the_time_before_it_is_set() {
    let mut world = World::new(0, 0);
    assert_eq!(world.clock.now(world.moment), None);
    assert_eq!(world.clock.at(0, world.moment), None);
    assert!(world.clock.state(world.moment).is_none());
    assert!(world.clock.keep(world.moment, 1, RATE).is_none());
    for source in [WINS.as_slice(), &LOSES].concat() {
        let mut world = World::new(0, 0);
        assert_eq!(world.offer(source, 0, 1000), Ok(Change::First));
        assert_eq!(world.clock.now(world.moment), Some(START));
        assert_eq!(world.clock.changed(), None, "the first time is no jump");
        assert_eq!((world.state().source, world.within()), (source, 1000));
    }
}

#[test]
fn it_goes_on_through_light_and_deep_sleep_and_a_restart() {
    let mut world = World::new(0, 0);
    world.offer(Source::Computer, 0, 1000).unwrap();
    for _ in 0..50 {
        world.awake(SECOND + 7);
        world.light_sleep(90 * SECOND + 3);
        world.deep_sleep(HOUR + 11);
        world.deep_sleep(0);
    }
    // The rate has 19 bits behind the point, which is 0.1 millionths.
    assert!(world.off().abs() <= 30, "{}", world.off());
    let state = world.state();
    let ago = (world.truth / 1000).abs_diff(state.ago_ms);
    assert!(ago <= 1005 && state.source == Source::Computer, "{state:?}");
}

/// Power off, and each other reset that starts the slow clock anew.
#[test]
fn a_slow_clock_that_began_again_means_unknown() {
    let mut world = World::new(0, 0);
    world.offer(Source::Computer, 0, 1000).unwrap();
    let kept = world.clock.keep(world.moment, 1000, RATE).unwrap();
    let start = Moment::default();
    assert!(!Clock::resume(&kept, start, 999, Some(RATE)).is_known());
    assert!(Clock::resume(&kept, start, 1000, Some(RATE)).is_known());
    assert!(!Clock::resume(&[0; LEN], start, 1000, Some(RATE)).is_known());
}

#[test]
fn a_reading_that_waited_counts_from_when_it_was_taken() {
    let mut world = World::new(0, 0);
    let reading = Reading {
        utc: START,
        taken: world.moment.since_start,
        within_ms: 1000,
        source: Source::Network,
    };
    world.awake(40 * SECOND);
    assert_eq!(world.clock.offer(reading, world.moment), Ok(Change::First));
    assert_eq!(world.off(), 0);
    assert_eq!(world.within(), 3000, "5 % of the wait");
    let later = Reading {
        taken: world.moment.since_start + 1,
        ..reading
    };
    assert_eq!(world.clock.offer(later, world.moment), Err(Refused::NotYet));
}

#[test]
fn a_moment_before_the_first_setting_gets_its_time() {
    let mut world = World::new(0, 0);
    world.awake(3 * SECOND);
    let (moment, time) = (world.moment.since_start, world.true_time());
    world.awake(HOUR);
    world.offer(Source::Phone, 0, 1000).unwrap();
    world.awake(HOUR);
    assert_eq!(world.clock.at(moment, world.moment), Some(time));
    let ahead = world.moment.since_start + 5 * SECOND;
    let time = Utc::from_millis(world.true_time().as_millis() + 5000);
    assert_eq!(world.clock.at(ahead, world.moment), Some(time));
}

#[test]
fn a_time_that_cannot_be_is_refused_from_everybody() {
    let possible = |utc: Utc, source| {
        let mut world = World::new(0, 0);
        let reading = Reading {
            utc,
            taken: 0,
            within_ms: 1000,
            source,
        };
        world.clock.offer(reading, world.moment)
    };
    let before = |utc: Utc| Utc::from_millis(utc.as_millis() - 1);
    let (first, end) = (utc(2026, 1, 1, 0, 0), utc(2100, 1, 1, 0, 0));
    for source in [WINS.as_slice(), &LOSES].concat() {
        for bad in [
            Utc::from_millis(0),
            before(first),
            end,
            Utc::from_millis(u64::MAX),
        ] {
            assert_eq!(
                possible(bad, source),
                Err(Refused::OutOfRange),
                "{source:?}"
            );
        }
        assert_eq!(possible(first, source), Ok(Change::First));
        assert_eq!(possible(before(end), source), Ok(Change::First));
    }
}

#[test]
fn the_more_exact_one_stays_if_both_agree() {
    let mut world = World::new(0, 0);
    world.offer(Source::Phone, 0, 1000).unwrap();
    // A phone that connects each minute changes nothing.
    for _ in 0..30 {
        world.awake(60 * SECOND);
        assert_eq!(world.offer(Source::Phone, 700, 1000), Ok(Change::Kept));
    }
    assert_eq!(world.off(), 0);
    // A better one counts, also from a source that does not win.
    assert_eq!(
        world.offer(Source::ClockPart, 100, 200),
        Ok(Change::Corrected)
    );
    assert_eq!((world.off(), world.within()), (100, 200));
    // After a long sleep, the reading is better.
    world.deep_sleep(10 * HOUR);
    assert!(world.within() > 1_700_000, "{}", world.within());
    assert_eq!(world.offer(Source::Phone, 0, 1000), Ok(Change::Corrected));
    assert_eq!((world.off(), world.within()), (0, 1000));
}

#[test]
fn two_sources_that_disagree() {
    let hour_ms = 3_600_000;
    for source in WINS {
        let mut world = World::new(0, 0);
        world.offer(Source::Computer, 0, 1000).unwrap();
        world.awake(SECOND);
        let from = world.clock.now(world.moment).unwrap();
        let jump = Jump {
            from,
            to: Utc::from_millis(from.as_millis() + hour_ms as u64),
            source,
        };
        assert_eq!(world.offer(source, hour_ms, 1000), Ok(Change::Jumped(jump)));
        assert_eq!(world.off(), hour_ms);
        // The program hears of it once, also after a restart in between.
        world.deep_sleep(0);
        let heard = world.clock.changed().unwrap();
        assert_eq!(heard.to.as_millis() / 1000, jump.to.as_millis() / 1000);
        assert_eq!(heard.from.as_millis() / 1000, jump.from.as_millis() / 1000);
        assert_eq!(heard.source, source);
        assert_eq!(world.clock.changed(), None);
        world.deep_sleep(0);
        assert_eq!(world.clock.changed(), None);
        assert!(
            world.clock.jump().is_some(),
            "`auris inspect power` still shows it"
        );
    }
    for source in LOSES {
        let mut world = World::new(0, 0);
        world.offer(Source::Computer, 0, 1000).unwrap();
        for wrong in [hour_ms, -hour_ms, 5000] {
            assert_eq!(world.offer(source, wrong, 1000), Err(Refused::Disagrees));
        }
        assert_eq!((world.off(), world.clock.changed()), (0, None));
    }
}

#[test]
fn two_seconds_are_a_correction_and_more_is_a_jump() {
    for (wrong, is_jump) in [(2000, false), (-2000, false), (2001, true), (-2001, true)] {
        let mut world = World::new(0, 0);
        world.offer(Source::Computer, 0, 0).unwrap();
        let change = world.offer(Source::Computer, wrong, 0).unwrap();
        assert_eq!(matches!(change, Change::Jumped(_)), is_jump, "{wrong}");
        assert_eq!(world.clock.changed().is_some(), is_jump);
        assert_eq!(world.off(), wrong);
    }
    // Also if both were right within what they allow.
    let mut world = World::new(0, 0);
    world.offer(Source::Computer, 0, 1000).unwrap();
    world.deep_sleep(DAY);
    let change = world.offer(Source::Computer, 30_000, 1000);
    assert!(matches!(change, Ok(Change::Jumped(_))), "{change:?}");
}

#[test]
fn it_learns_how_fast_the_crystal_runs() {
    for wrong in [-40, 0, 40] {
        let mut world = World::new(wrong, 9_000);
        world.offer(Source::Computer, 0, 100).unwrap();
        world.awake(DAY);
        let before = world.off();
        assert!((before - wrong * 86_400 / 1000).abs() <= 1, "{before}");
        world.offer(Source::Computer, 0, 100).unwrap();
        world.awake(10 * DAY);
        // A tenth of what it was, and still within what it says.
        assert!(world.off().abs() < 2_100, "{wrong}: {}", world.off());
        assert!(world.off().unsigned_abs() <= world.within());
        assert!(world.within() < 12_000, "{}", world.within());
        // It stays known through a restart.
        world.deep_sleep(0);
        let before = world.off();
        world.awake(10 * DAY);
        assert!((world.off() - before).abs() < 2_100, "{wrong}");
    }
}

#[test]
fn it_learns_how_fast_the_slow_clock_runs() {
    for wrong in [-30_000, 0, 30_000] {
        let mut world = World::new(20, wrong);
        world.offer(Source::Phone, 0, 1000).unwrap();
        for _ in 0..96 {
            world.awake(2 * SECOND);
            world.deep_sleep(898 * SECOND);
        }
        let expected = wrong * 86_400 / 1000 * 898 / 900;
        assert!((world.off() - expected).abs() < 1000, "{}", world.off());
        world.offer(Source::Phone, 0, 1000).unwrap();
        world.awake(SECOND);
        world.deep_sleep(DAY);
        assert!(world.off().abs() < 3_500, "{wrong}: {}", world.off());
        // Light sleep is counted by the same clock.
        let before = world.off();
        world.light_sleep(DAY);
        assert!((world.off() - before).abs() < 3_500, "{wrong}");
    }
}

/// Which of the two clocks was wrong, nobody could say.
#[test]
fn a_mixed_stretch_teaches_nothing() {
    let mut world = World::new(0, 20_000);
    world.offer(Source::Computer, 0, 1000).unwrap();
    world.awake(DAY);
    world.deep_sleep(DAY);
    world.offer(Source::Computer, 0, 1000).unwrap();
    world.deep_sleep(DAY);
    assert!((world.off() - 1_728_000).abs() < 1000, "{}", world.off());
    // The next stretch began there, and was only sleep.
    world.offer(Source::Computer, 0, 1000).unwrap();
    world.deep_sleep(DAY);
    assert!(world.off().abs() < 4000, "{}", world.off());
}

#[test]
fn a_short_stretch_teaches_nothing() {
    let mut world = World::new(80, 0);
    world.offer(Source::Computer, 0, 0).unwrap();
    world.awake(23 * HOUR);
    world.offer(Source::Computer, 0, 0).unwrap();
    world.awake(DAY / 2);
    assert!(world.off() > 3_400, "{}", world.off());
}

/// A source that is wrong moves the time, because nobody can know better. It must not spoil the drift as well.
#[test]
fn a_wrong_source_teaches_nothing() {
    for wrong in [600_000, -600_000, 40_000, -40_000] {
        let mut world = World::new(0, 0);
        world.offer(Source::Computer, 0, 1000).unwrap();
        world.awake(DAY);
        assert!(matches!(
            world.offer(Source::Phone, wrong, 1000),
            Ok(Change::Jumped(_))
        ));
        assert!(matches!(
            world.offer(Source::Computer, 0, 1000),
            Ok(Change::Jumped(_))
        ));
        world.awake(DAY);
        assert_eq!(world.off(), 0, "{wrong}");
        // One that does not win teaches nothing, even if it agrees.
        world.offer(Source::Program, 5_000, 6_000).unwrap();
        world.awake(DAY);
        assert_eq!(world.off(), 0);
    }
}

/// The clocks changed more than was thought. That looks like a wrong source at first, and it learns again.
#[test]
fn it_learns_again_after_a_change() {
    let mut world = World::new(0, 0);
    let day = |world: &mut World| {
        for _ in 0..24 {
            world.deep_sleep(HOUR);
        }
    };
    world.offer(Source::Computer, 0, 100).unwrap();
    day(&mut world);
    world.offer(Source::Computer, 0, 100).unwrap();
    world.slow += 30_000;
    for _ in 0..3 {
        day(&mut world);
        world.offer(Source::Computer, 0, 100).unwrap();
    }
    day(&mut world);
    assert!(world.off().abs() < 5_000, "{}", world.off());
}

/// Whatever happens in whatever order: as long as no source lies, the clock is never further off than it says.
#[test]
fn it_never_promises_too_much() {
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for run in 0..400 {
        let crystal = random.below(180) as i64 - 90;
        let slow = random.below(90_000) as i64 - 45_000;
        let mut world = World::new(crystal, slow);
        for _ in 0..150 {
            match random.below(6) {
                0 => world.awake(random.below(3 * DAY)),
                1 => world.awake(random.below(HOUR)),
                2 => world.light_sleep(random.below(2 * DAY)),
                3 => world.deep_sleep(random.below(5 * DAY)),
                4 => world.deep_sleep(random.below(HOUR)),
                _ => {
                    let within = random.one_of(&[10, 1000, 1000, 1000, 30_000]);
                    let wrong = random.below(2 * u64::from(within) + 1) as i64 - i64::from(within);
                    let source = random.one_of(&[
                        Source::Computer,
                        Source::Phone,
                        Source::ClockPart,
                        Source::Network,
                        Source::Program,
                    ]);
                    let known = world.clock.is_known();
                    let before = known.then(|| (world.off(), world.within()));
                    let result = world.offer(source, wrong, within);
                    // The rules once more, one after the other.
                    let expected = match before {
                        None => Ok(Change::First),
                        Some((off, ours)) => {
                            assert!((off - wrong).unsigned_abs() <= ours + u64::from(within) + 2);
                            let far = (off - wrong).abs() > 2000;
                            let is_near_the_limit = ours.abs_diff(2 * u64::from(within)) <= 2
                                || (off - wrong).abs().abs_diff(2000) <= 2;
                            match (ours > 2 * u64::from(within), far) {
                                _ if is_near_the_limit => result,
                                (false, _) => Ok(Change::Kept),
                                (true, false) => Ok(Change::Corrected),
                                (true, true) => Ok(Change::Jumped(world.clock.jump().unwrap())),
                            }
                        }
                    };
                    assert_eq!(result, expected, "{run}");
                }
            }
            if world.clock.is_known() {
                let (off, within) = (world.off().unsigned_abs(), world.within());
                assert!(off <= within + 1, "{run}: {off} ms off, and says {within}");
            }
        }
    }
}

#[test]
fn what_is_kept_comes_back() {
    let mut world = World::new(35, -20_000);
    world.offer(Source::Network, 0, 1500).unwrap();
    world.awake(2 * DAY);
    world.offer(Source::Phone, 0, 700).unwrap();
    world.offer(Source::Computer, 90_000, 700).unwrap();
    world.awake(DAY + 1);
    let kept = world.clock.keep(world.moment, 77, RATE).unwrap();
    let mut back = Clock::resume(&kept, world.moment, 77, Some(RATE));
    let again = back.keep(world.moment, 77, RATE).unwrap();
    // Only the allowance for the start is new.
    let differ: Vec<_> = (0..LEN).filter(|&at| kept[at] != again[at]).collect();
    assert!(differ.iter().all(|at| (20..24).contains(at)), "{differ:?}");
    assert_eq!(
        back.state(world.moment).unwrap().within_ms,
        world.within() + 200
    );
}

#[test]
fn it_says_what_inspect_power_shows() {
    let text = |clock: &Clock, zone: Option<&Zone>, moment| {
        let mut out = String::new();
        show(&mut out, clock, zone, moment).unwrap();
        out
    };
    let mut world = World::new(0, 0);
    let unknown = "time       unknown. Nothing has set it since the power came on\n";
    assert_eq!(text(&world.clock, Some(&BERLIN), world.moment), unknown);
    world.offer(Source::Computer, 0, 1000).unwrap();
    world.awake(3 * HOUR + 61 * SECOND);
    let first = "time       2027-01-15 11:01:01 UTC, set by a computer 3 h 1 min ago, within 3 s\n";
    assert_eq!(text(&world.clock, None, world.moment), first);
    let local = "local      2027-01-15 12:01:01, UTC+01:00\n";
    let all = String::from(first) + local;
    assert_eq!(text(&world.clock, Some(&BERLIN), world.moment), all);
    world.offer(Source::Phone, -3_600_000, 1000).unwrap();
    let shown = text(&world.clock, Some(&Zone::new("AAA3:30")), world.moment);
    let jump = "last jump  from 2027-01-15 11:01:01 UTC to 2027-01-15 10:01:01 UTC, by a phone\n";
    assert!(shown.ends_with(jump), "{shown}");
    assert!(
        shown.contains("local      2027-01-15 06:31:01, UTC-03:30\n"),
        "{shown}"
    );
    assert!(
        shown.contains("set by a phone 0 s ago, within 1 s\n"),
        "{shown}"
    );
}
