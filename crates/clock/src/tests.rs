//! Each rule is compared with a second version that is slow and simple.

use std::{format, string::String, vec::Vec};

mod cable;
mod daily;
mod rules;
mod schedule;
mod zones;

use crate::{Utc, Zone};

const DAY: u64 = 86_400;

/// Days since 1970, found by counting them one by one.
fn day_of(year: u16, month: u8, day: u8) -> u64 {
    let mut days = 0;
    for y in 1970..year {
        days += if is_leap(y) { 366 } else { 365 };
    }
    for m in 1..month {
        days += u64::from(length(year, m));
    }
    days + u64::from(day) - 1
}

fn is_leap(year: u16) -> bool {
    year.is_multiple_of(400) || year.is_multiple_of(4) && !year.is_multiple_of(100)
}

fn length(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Such as `utc(2026, 3, 29, 1, 0)`.
fn utc(year: u16, month: u8, day: u8, hour: u64, minute: u64) -> Utc {
    let seconds = day_of(year, month, day) * DAY + hour * 3600 + minute * 60;
    Utc::from_millis(seconds * 1000)
}

fn wall(zone: &Zone, utc: Utc) -> String {
    format!("{}", zone.local(utc))
}

const BERLIN: Zone = Zone::new("CET-1CEST,M3.5.0,M10.5.0/3");

/// The same numbers in each run.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize]
    }
}

fn minutes(from: Utc, to: Utc, step: u64) -> Vec<Utc> {
    let range = from.as_millis()..to.as_millis();
    range
        .step_by(step as usize * 60_000)
        .map(Utc::from_millis)
        .collect()
}
