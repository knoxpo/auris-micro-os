use std::{collections::BTreeSet, vec::Vec};

use super::{BERLIN, Random, minutes, utc, wall};
use crate::{Daily, Night, Utc, Zone};

const HALF_PAST_TWO: u16 = 150;
const SEVEN: u16 = 7 * 60;

fn later(utc: Utc, minutes: u64) -> Utc {
    Utc::from_millis(utc.as_millis() + minutes * 60_000)
}

fn day(zone: &Zone, now: Utc) -> i64 {
    (now.as_millis() as i64 / 1000 + i64::from(zone.offset(now))) / 86_400
}

/// Looks at the wall each minute, and writes down each day that it ran on.
struct Slow {
    minute: u16,
    ran: BTreeSet<i64>,
    shown: Option<(i64, u16)>,
}

impl Slow {
    fn look(&mut self, zone: &Zone, now: Utc) -> bool {
        let local = zone.local(now);
        let shown = (
            day(zone, now),
            u16::from(local.hour) * 60 + u16::from(local.minute),
        );
        let before = self.shown.replace(shown);
        // It shows that minute, or has just gone over it.
        let is_due = shown.1 == self.minute
            || before.is_some_and(|(day, minute)| {
                day == shown.0 && minute < self.minute && self.minute < shown.1
            });
        is_due && self.ran.insert(shown.0)
    }
}

/// A year with both changes of summer time, minute by minute.
#[test]
fn each_day_of_a_year_runs_once() {
    let begin = utc(2026, 1, 1, 0, 0);
    let year = minutes(begin, utc(2027, 1, 1, 0, 0), 1);
    let new_york = Zone::new("EST5EDT,M3.2.0,M11.1.0");
    for zone in [BERLIN, new_york] {
        for minute in [0, 90, 120, HALF_PAST_TWO, 180, SEVEN, 1439] {
            let mut entry = Daily::new(minute, begin, &zone);
            let mut slow = Slow {
                minute,
                ran: BTreeSet::new(),
                shown: None,
            };
            let mut next = entry.next(begin, &zone);
            let mut count = 0;
            for &now in &year {
                // The first look of the slow one is the first moment, which is already done.
                let expected = slow.look(&zone, now) && now != begin;
                assert_eq!(entry.due(now, &zone), u32::from(expected), "{minute} {now}");
                if expected {
                    assert_eq!(now, next, "{minute}");
                    next = entry.next(now, &zone);
                    count += 1;
                }
                assert!(next > now);
            }
            assert!((364..=366).contains(&count), "{minute}: {count}");
        }
    }
}

#[test]
fn the_missing_hour_runs_at_three_and_the_double_one_once() {
    let mut entry = Daily::new(HALF_PAST_TWO, utc(2026, 3, 28, 12, 0), &BERLIN);
    let next = entry.next(utc(2026, 3, 28, 12, 0), &BERLIN);
    assert_eq!(wall(&BERLIN, next), "2026-03-29 03:00:00");
    assert_eq!(
        entry.due(Utc::from_millis(next.as_millis() - 1), &BERLIN),
        0
    );
    assert_eq!(entry.due(next, &BERLIN), 1);
    assert_eq!(entry.due(later(next, 30), &BERLIN), 0);

    let mut entry = Daily::new(HALF_PAST_TWO, utc(2026, 10, 24, 12, 0), &BERLIN);
    let first = entry.next(utc(2026, 10, 24, 12, 0), &BERLIN);
    assert_eq!(first, utc(2026, 10, 25, 0, 30));
    assert_eq!(entry.due(first, &BERLIN), 1);
    let second = later(first, 60);
    assert_eq!(wall(&BERLIN, second), wall(&BERLIN, first));
    assert_eq!(entry.due(second, &BERLIN), 0);
    let next = entry.next(second, &BERLIN);
    assert_eq!(wall(&BERLIN, next), "2026-10-26 02:30:00");
}

#[test]
fn a_jump_forward_runs_once_and_says_how_many_were_passed() {
    let now = utc(2026, 5, 4, 3, 0);
    let mut entry = Daily::new(SEVEN, now, &BERLIN);
    // Over one of them.
    assert_eq!(entry.due(utc(2026, 5, 4, 8, 0), &BERLIN), 1);
    // Over five.
    assert_eq!(entry.due(utc(2026, 5, 9, 8, 0), &BERLIN), 5);
    assert_eq!(entry.due(utc(2026, 5, 9, 8, 1), &BERLIN), 0);
}

#[test]
fn a_jump_back_runs_nothing_again() {
    let mut entry = Daily::new(SEVEN, utc(2026, 5, 4, 3, 0), &BERLIN);
    assert_eq!(entry.due(utc(2026, 5, 4, 5, 0), &BERLIN), 1);
    // Back before it on the same day, and then over it once more.
    let before = utc(2026, 5, 4, 4, 0);
    assert_eq!(entry.due(before, &BERLIN), 0);
    assert_eq!(entry.next(before, &BERLIN), utc(2026, 5, 5, 5, 0));
    assert_eq!(entry.due(utc(2026, 5, 4, 5, 0), &BERLIN), 0);
    assert_eq!(entry.due(utc(2026, 5, 5, 5, 0), &BERLIN), 1);

    // The time was a year ahead. At most one day is left out, and not a year.
    let mut entry = Daily::new(SEVEN, utc(2027, 5, 4, 12, 0), &BERLIN);
    let now = utc(2026, 5, 4, 3, 0);
    assert_eq!(entry.next(now, &BERLIN), utc(2026, 5, 5, 5, 0));
    assert_eq!(entry.due(now, &BERLIN), 0);
    assert_eq!(entry.due(utc(2026, 5, 4, 5, 0), &BERLIN), 0);
    assert_eq!(entry.due(utc(2026, 5, 5, 5, 0), &BERLIN), 1);
}

#[test]
fn the_first_time_that_is_known_catches_nothing_up() {
    let now = utc(2026, 5, 4, 12, 0);
    let mut entry = Daily::new(SEVEN, now, &BERLIN);
    assert_eq!(entry.due(now, &BERLIN), 0);
    assert_eq!(entry.next(now, &BERLIN), utc(2026, 5, 5, 5, 0));
}

/// Any jumps in any order: no day twice, and with those that are reported, none is left out.
#[test]
fn no_jump_makes_a_day_run_twice() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..300 {
        let minute = random.below(1440) as u16;
        let mut now = utc(2026, 1 + random.below(12) as u8, 5, random.below(24), 0);
        let mut entry = Daily::new(minute, now, &BERLIN);
        let mut ran = Vec::new();
        let mut latest = now;
        for _ in 0..200 {
            now = match random.below(12) {
                0 => later(now, random.below(6 * 1440)),
                1 => Utc::from_millis(now.as_millis() - random.below(1440) * 60_000),
                _ => later(now, random.below(300)),
            };
            // Never more than a day behind the latest time that it has seen. Then days come again.
            latest = latest.max(now);
            now = now.max(Utc::from_millis(latest.as_millis() - 86_400_000));
            let due = entry.due(now, &BERLIN);
            let next = entry.next(now, &BERLIN);
            assert!(next > now && next <= later(now, 3 * 1440), "{now} {next}");
            if due > 0 {
                let last = day(&BERLIN, now)
                    - i64::from(BERLIN.when(day(&BERLIN, now) as i32, minute) > now);
                ran.extend((0..i64::from(due)).rev().map(|back| last - back));
            }
        }
        let in_a_row = ran.windows(2).all(|two| two[1] == two[0] + 1);
        assert!(in_a_row, "{minute} {ran:?}");
    }
}

/// Off from 22:00 to 06:30.
const NIGHT: Night = Night {
    begins: 22 * 60,
    ends: 6 * 60 + 30,
};

#[test]
fn a_jump_into_the_night_leaves_a_minute() {
    let evening = utc(2026, 5, 4, 21, 0);
    assert!(NIGHT.holds(evening, &BERLIN), "it is 23:00 there");
    assert_eq!(NIGHT.off_in(evening, &BERLIN, None, None), Some(0));
    assert_eq!(NIGHT.off_in(evening, &BERLIN, Some(0), None), Some(60_000));
    assert_eq!(
        NIGHT.off_in(evening, &BERLIN, Some(20_000), None),
        Some(40_000)
    );
    assert_eq!(NIGHT.off_in(evening, &BERLIN, Some(70_000), None), Some(0));
    let after = Some(300_000);
    assert_eq!(NIGHT.off_in(evening, &BERLIN, Some(0), after), after);
    let noon = utc(2026, 5, 4, 10, 0);
    assert_eq!(NIGHT.off_in(noon, &BERLIN, Some(0), None), None);
}

#[test]
fn the_night_is_right_in_every_minute_of_a_year() {
    let ends_in_the_hour_that_changes = Night {
        begins: 23 * 60,
        ends: HALF_PAST_TWO,
    };
    let begins_there = Night {
        begins: HALF_PAST_TWO,
        ends: SEVEN,
    };
    let nights = [NIGHT, ends_in_the_hour_that_changes, begins_there];
    for night in nights {
        // Begin and end happen once each day, and whichever came last counts.
        let [mut begins, mut ends] = [night.begins, night.ends].map(|minute| Slow {
            minute,
            ran: BTreeSet::new(),
            shown: None,
        });
        let mut is_night = None;
        for now in minutes(utc(2026, 1, 1, 0, 0), utc(2027, 1, 1, 0, 0), 1) {
            if begins.look(&BERLIN, now) {
                is_night = Some(true);
            }
            if ends.look(&BERLIN, now) {
                is_night = Some(false);
            }
            if let Some(is_night) = is_night {
                assert_eq!(night.holds(now, &BERLIN), is_night, "{night:?} {now}");
            }
        }
    }
}
