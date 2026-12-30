use std::{format, string::ToString, vec::Vec};

use super::{BERLIN, DAY, day_of, is_leap, length, minutes, utc, wall};
use crate::{Utc, Weekday, Zone};

#[test]
fn the_calendar_agrees_with_counting_days() {
    let mut day = 0;
    for year in 1970..2100 {
        for month in 1..=12 {
            for of_month in 1..=length(year, month) {
                let local = Zone::UTC.local(Utc::from_millis((day * DAY + 3_723) * 1000 + 999));
                assert_eq!(
                    (local.year, local.month, local.day),
                    (year, month, of_month)
                );
                assert_eq!((local.hour, local.minute, local.second), (1, 2, 3));
                // The first day of 1970 was a Thursday.
                assert_eq!(local.weekday as u64, (day + 3) % 7);
                day += 1;
            }
        }
    }
    assert_eq!(day, day_of(2100, 1, 1));
    let text = utc(2026, 12, 29, 14, 2).to_string();
    assert_eq!(text, "2026-12-29 14:02:00 UTC");
    let weekday = Zone::UTC.local(utc(2026, 12, 29, 0, 0)).weekday;
    assert_eq!(weekday, Weekday::Tuesday);
}

/// How a day is named in the slow version.
#[derive(Clone, Copy)]
enum Day {
    /// Month, which one of that weekday (5 is the last), and the weekday with Monday as 0.
    Nth(u8, usize, u64),
    /// The number in a year without the 29 February, from 1.
    Plain(u64),
    /// The number from 0.
    Any(u64),
}

struct Slow {
    line: &'static str,
    /// Minutes ahead of UTC.
    normal: i64,
    summer: i64,
    /// Day and minutes from its start, on the wall.
    begins: (Day, i64),
    ends: (Day, i64),
}

const SUNDAY: u64 = 6;

const ZONES: [Slow; 9] = [
    Slow {
        line: "CET-1CEST,M3.5.0,M10.5.0/3",
        normal: 60,
        summer: 120,
        begins: (Day::Nth(3, 5, SUNDAY), 120),
        ends: (Day::Nth(10, 5, SUNDAY), 180),
    },
    Slow {
        line: "EST5EDT,M3.2.0,M11.1.0",
        normal: -300,
        summer: -240,
        begins: (Day::Nth(3, 2, SUNDAY), 120),
        ends: (Day::Nth(11, 1, SUNDAY), 120),
    },
    // In the south, and only half an hour.
    Slow {
        line: "<+1030>-10:30<+11>-11,M10.1.0,M4.1.0",
        normal: 630,
        summer: 660,
        begins: (Day::Nth(10, 1, SUNDAY), 120),
        ends: (Day::Nth(4, 1, SUNDAY), 120),
    },
    // In Ireland, the winter is the exception.
    Slow {
        line: "IST-1GMT0,M10.5.0,M3.5.0/1",
        normal: 60,
        summer: 0,
        begins: (Day::Nth(10, 5, SUNDAY), 120),
        ends: (Day::Nth(3, 5, SUNDAY), 60),
    },
    // On the day before, and more than a day later.
    Slow {
        line: "<-02>2<-01>,M3.5.0/-1,M10.5.0/0",
        normal: -120,
        summer: -60,
        begins: (Day::Nth(3, 5, SUNDAY), -60),
        ends: (Day::Nth(10, 5, SUNDAY), 0),
    },
    Slow {
        line: "EET-2EEST,M3.4.4/50,M10.4.4/50",
        normal: 120,
        summer: 180,
        begins: (Day::Nth(3, 4, 3), 3000),
        ends: (Day::Nth(10, 4, 3), 3000),
    },
    Slow {
        line: "AAA-3BBB-4:30:00,J60/0,J300/24",
        normal: 180,
        summer: 270,
        begins: (Day::Plain(60), 0),
        ends: (Day::Plain(300), 1440),
    },
    Slow {
        line: "AAA3BBB,59/0:30,300",
        normal: -180,
        summer: -120,
        begins: (Day::Any(59), 30),
        ends: (Day::Any(300), 120),
    },
    Slow {
        line: "AAA3BBB,M12.5.6/1,M2.5.1",
        normal: -180,
        summer: -120,
        begins: (Day::Nth(12, 5, 5), 60),
        ends: (Day::Nth(2, 5, 0), 120),
    },
];

impl Slow {
    /// Minutes since 1970 on the wall, by looking at each day of the year.
    fn moment(year: u16, (day, minutes): (Day, i64)) -> i64 {
        let first = day_of(year, 1, 1);
        let mut days = Vec::new();
        for month in 1..=12 {
            days.extend((1..=length(year, month)).map(|of_month| (month, of_month)));
        }
        let found = match day {
            Day::Any(day) => day,
            Day::Plain(day) => {
                let mut plain = (0..).zip(&days).filter(|(_, date)| **date != (2, 29));
                plain.nth(day as usize - 1).unwrap().0
            }
            Day::Nth(month, which, weekday) => {
                let days = (0..)
                    .zip(&days)
                    .filter(|(number, (m, _))| *m == month && (first + number + 3) % 7 == weekday);
                let days: Vec<_> = days.map(|(number, _)| number).collect();
                days[(which - 1).min(days.len() - 1)]
            }
        };
        ((first + found) * 1440) as i64 + minutes
    }

    /// Minutes ahead of UTC at this moment, from a list of all changes.
    fn offset(changes: &[(i64, i64)], minute: i64) -> i64 {
        let before = changes.iter().take_while(|(at, _)| *at <= minute);
        before.last().unwrap().1
    }

    fn changes(&self) -> Vec<(i64, i64)> {
        let mut all: Vec<_> = (2024..2031)
            .flat_map(|year| {
                [
                    (Self::moment(year, self.begins) - self.normal, self.summer),
                    (Self::moment(year, self.ends) - self.summer, self.normal),
                ]
            })
            .collect();
        all.sort_unstable();
        all
    }
}

#[test]
fn every_quarter_of_an_hour_of_three_years_is_right() {
    // 2028 is a leap year.
    let all = minutes(utc(2026, 1, 1, 0, 0), utc(2029, 1, 1, 0, 0), 15);
    for slow in &ZONES {
        let zone = Zone::parse(slow.line).unwrap();
        let changes = slow.changes();
        for &now in &all {
            let minute = (now.as_millis() / 60_000) as i64;
            let offset = Slow::offset(&changes, minute);
            assert_eq!(
                i64::from(zone.offset(now)),
                offset * 60,
                "{} {now}",
                slow.line
            );
            let there = Utc::from_millis(((minute + offset) * 60_000) as u64);
            assert_eq!(zone.local(now), Zone::UTC.local(there));
        }
        // And to the second.
        for &(change, offset) in changes.iter().filter(|(at, _)| *at > 29_500_000) {
            let at = Utc::from_millis(change as u64 * 60_000);
            let before = Utc::from_millis(at.as_millis() - 1);
            assert_eq!(i64::from(zone.offset(at)), offset * 60, "{}", slow.line);
            assert_ne!(zone.offset(before), zone.offset(at), "{}", slow.line);
        }
    }
}

/// The moment of each time on the wall, by looking at every minute.
#[test]
fn a_time_on_the_wall_is_found_also_if_it_is_missing_or_comes_twice() {
    for slow in &ZONES {
        let zone = Zone::parse(slow.line).unwrap();
        let first = day_of(2028, 1, 1);
        // Every minute, with the minute that the wall shows then.
        let all: Vec<_> = minutes(utc(2027, 12, 30, 0, 0), utc(2029, 1, 3, 0, 0), 1)
            .into_iter()
            .map(|now| {
                let shown = (now.as_millis() / 1000) as i64 + i64::from(zone.offset(now));
                (now, shown / 60)
            })
            .collect();
        let mut from = 0;
        for day in first..first + 366 {
            // The first minute that belongs to this day or a later one is not far.
            from += all[from..]
                .iter()
                .position(|(_, shown)| *shown >= (day * 1440) as i64)
                .unwrap()
                .saturating_sub(120);
            let near = &all[from..from + 2000];
            for minute in [0, 1, 29, 30, 60, 90, 119, 120, 150, 179, 180, 1410, 1439] {
                let wanted = (day * 1440 + minute) as i64;
                let exact = near.iter().find(|(_, shown)| *shown == wanted);
                // The clock goes from before it to behind it: the summer begins.
                let skipped = near
                    .windows(2)
                    .find(|two| two[0].1 < wanted && wanted < two[1].1);
                let expected = exact.or(skipped.map(|two| &two[1])).unwrap().0;
                let found = zone.when(day as i32, minute as u16);
                assert_eq!(found, expected, "{} day {day} minute {minute}", slow.line);
            }
        }
    }
    assert!(is_leap(2028));
}

#[test]
fn places_that_everybody_can_look_up() {
    let india = Zone::new("IST-5:30");
    assert_eq!(wall(&india, utc(2026, 7, 1, 20, 0)), "2026-07-02 01:30:00");
    let new_year = utc(2026, 12, 31, 23, 0);
    assert_eq!(wall(&BERLIN, new_year), "2027-01-01 00:00:00");
    let last = Utc::from_millis(utc(2026, 3, 29, 1, 0).as_millis() - 1);
    assert_eq!(wall(&BERLIN, last), "2026-03-29 01:59:59");
    assert_eq!(wall(&BERLIN, utc(2026, 3, 29, 1, 0)), "2026-03-29 03:00:00");
    assert_eq!(
        wall(&BERLIN, utc(2026, 10, 25, 0, 30)),
        "2026-10-25 02:30:00"
    );
    assert_eq!(
        wall(&BERLIN, utc(2026, 10, 25, 1, 30)),
        "2026-10-25 02:30:00"
    );
}

#[test]
fn a_wrong_line_is_refused_and_says_why() {
    for good in [
        "UTC0",
        "<UTC>0",
        "<-03>3",
        "MSK-3",
        "CET-1CEST,M3.5.0,M10.5.0/3",
    ] {
        assert!(Zone::parse(good).is_ok(), "{good}");
    }
    assert_eq!(Zone::parse("UTC0"), Ok(Zone::UTC));
    for (bad, why) in [
        ("", "3 letters"),
        ("Europe/Berlin", "a number"),
        ("CE-1", "3 letters"),
        ("<+0-3", "< and >"),
        ("CET", "a number"),
        ("CET-25", "a number"),
        ("CET-1:60", "a number"),
        ("CET-1000", "a number"),
        ("CET-1CEST", "when that begins"),
        ("CET-1CEST,M3.5.0", "a comma"),
        ("CET-1CEST,M3.5.0,M10.5.0/3,", "behind its end"),
        ("CET-1CEST,M3.5.0,M10.5.0/168", "a number"),
        ("CET-1CEST,M13.5.0,M10.5.0", "a number"),
        ("CET-1CEST,M0.5.0,M10.5.0", "M3.5.0"),
        ("CET-1CEST,M3.0.0,M10.5.0", "M3.5.0"),
        ("CET-1CEST,M3.6.0,M10.5.0", "a number"),
        ("CET-1CEST,M3.5.7,M10.5.0", "a number"),
        ("CET-1CEST,M3.5,M10.5.0", "a number"),
        ("CET-1CEST,J0,M10.5.0", "J1"),
        ("CET-1CEST,366,M10.5.0", "a number"),
        ("CET-1 ", "3 letters"),
        ("CET-1\u{e9}", "3 letters"),
    ] {
        let problem = Zone::parse(bad).unwrap_err().to_string();
        assert!(problem.contains(why), "{bad}: {problem}");
    }
    // Whatever comes in, it answers.
    let line = "<+0330>-3:30CEST,M3.5.0/-1:00,J300/24";
    for at in 0..line.len() {
        for byte in 0..128u8 {
            let mut bytes = line.as_bytes().to_vec();
            bytes[at] = byte;
            let zone = Zone::parse(std::str::from_utf8(&bytes).unwrap());
            let _ = zone.map(|zone| format!("{}", zone.local(utc(2026, 6, 1, 0, 0))));
            let _ = Zone::parse(&line[..at]);
        }
    }
}
