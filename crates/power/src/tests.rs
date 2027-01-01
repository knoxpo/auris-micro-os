//! A made-up battery with a made-up clock.

extern crate std;

use std::{format, string::String};

use super::{Level::*, *};

/// Takes readings at these seconds, and compares each answer.
fn play(steps: &[(u64, Option<u32>, Level)]) {
    let mut battery = Battery::new(3500, 3700);
    for (i, &(at, millivolts, expected)) in steps.iter().enumerate() {
        let level = battery.update(at * SECOND_US, millivolts);
        assert_eq!(level, expected, "step {i} at {at} s");
    }
}

#[test]
fn enough_only_after_ten_good_seconds() {
    play(&[
        (1, Some(3700), Unknown),
        (6, Some(4200), Unknown),
        (10, Some(3700), Unknown),
        (11, Some(3700), Enough),
    ]);
    // To the microsecond.
    let mut battery = Battery::new(3500, 3700);
    assert_eq!(battery.update(5, Some(3700)), Unknown);
    assert_eq!(battery.update(4 + HOLD_US, Some(3700)), Unknown);
    assert_eq!(battery.update(5 + HOLD_US, Some(3700)), Enough);
}

#[test]
fn a_start_between_the_limits_is_low() {
    play(&[(0, Some(3699), Low), (60, Some(3500), Low)]);
}

#[test]
fn low_at_once_and_between_the_limits_nothing_changes() {
    play(&[
        (0, Some(3900), Unknown),
        (10, Some(3900), Enough),
        (12, Some(3699), Enough),
        (14, Some(3500), Enough),
        (16, Some(3499), Low),
        (18, Some(3500), Low),
        (20, Some(3699), Low),
        // The load is gone, and the battery recovers.
        (22, Some(3700), Low),
        (31, Some(3700), Low),
        (32, Some(3700), Enough),
    ]);
}

#[test]
fn one_dip_starts_the_ten_seconds_again() {
    play(&[
        (0, Some(3400), Low),
        (2, Some(3800), Low),
        (9, Some(3699), Low),
        (11, Some(3800), Low),
        (20, Some(3800), Low),
        (21, Some(3800), Enough),
    ]);
}

#[test]
fn a_failed_reading_forgets_everything() {
    play(&[
        (0, None, Unknown),
        (1, Some(3800), Unknown),
        (11, Some(3800), Enough),
        (12, None, Unknown),
        (13, Some(3800), Unknown),
        (22, Some(3800), Unknown),
        (23, Some(3800), Enough),
        (24, Some(3000), Low),
        (25, None, Unknown),
    ]);
}

#[test]
fn a_gap_between_readings_proves_nothing() {
    // 30 seconds are still fine.
    play(&[(0, Some(3800), Unknown), (30, Some(3800), Enough)]);
    play(&[
        (0, Some(3800), Unknown),
        (31, Some(3800), Unknown),
        (41, Some(3800), Enough),
        (72, Some(3600), Low),
    ]);
}

#[test]
#[should_panic(expected = "low_mv has to be below enough_mv")]
fn limits_that_are_the_same_are_refused() {
    Battery::new(3700, 3700);
}

#[test]
fn the_last_answer_wears_off() {
    let latest = Latest::new();
    let at = |s: u64| latest.is_enough(s * SECOND_US);
    assert!(!at(0) && !at(1000));
    // Halfway through a second. The answer may end up to a second early, and never late.
    latest.set(1000 * SECOND_US + SECOND_US / 2, Enough);
    assert!(at(1000) && at(1029) && !at(1030) && !at(1_000_000));
    for no in [Low, Unknown] {
        latest.set(2000 * SECOND_US, Enough);
        assert!(at(2000));
        latest.set(2001 * SECOND_US, no);
        assert!(!at(2001));
    }
    // At the end of the count, no old answer comes back.
    latest.set(u64::MAX, Enough);
    assert!(!latest.is_enough(u64::MAX));
}

#[test]
fn it_says_what_inspect_power_shows() {
    let why: &dyn Debug = &"TooLow";
    let waits = "no, it was too low, and has to be high enough for 10 s";
    for (voltage, level, age, battery, enough) in [
        (
            Ok((3912, true)),
            Enough,
            1_999_999,
            "3912 mV, calibrated, 1",
            "yes",
        ),
        (
            Ok((3912, false)),
            Enough,
            29_000_000,
            "3912 mV, not calibrated, 29",
            "yes",
        ),
        (
            Ok((3912, true)),
            Enough,
            30_000_000,
            "3912 mV, calibrated, 30",
            "no, the last reading is too old",
        ),
        (Ok((3400, true)), Low, 0, "3400 mV, calibrated, 0", waits),
        // It recovers.
        (Ok((3912, true)), Low, 0, "3912 mV, calibrated, 0", waits),
        (
            Ok((3912, true)),
            Unknown,
            0,
            "3912 mV, calibrated, 0",
            "no, not high enough for 10 s yet",
        ),
        (
            Err(why),
            Unknown,
            0,
            "no voltage: \"TooLow\", 0",
            "no, without a voltage",
        ),
    ] {
        let at = 60 * SECOND_US;
        let mut out = String::new();
        show(&mut out, voltage, level, at, at + age).unwrap();
        assert_eq!(
            out,
            format!("battery    {battery} s ago\nenough     {enough}\n")
        );
    }
}
