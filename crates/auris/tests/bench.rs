//! The histogram of `auris::bench`, which itself is only there on the chip.
#![deny(unsafe_code)]

#[path = "../src/bench/histogram.rs"]
mod histogram;

use histogram::Histogram;

#[test]
fn the_median_and_the_longest_come_out() {
    let mut times = Histogram::new(24);
    for _ in 0..98 {
        times.add(100);
    }
    times.add(200);
    times.add(5000);
    // The end of the step from 96 to 120.
    assert_eq!(times.below(50), 120);
    assert_eq!(times.below(99), 216);
    assert_eq!(times.below(100), 5000);
    assert_eq!(times.longest(), 5000);
}

#[test]
fn a_long_sample_makes_the_steps_wider_and_loses_none() {
    let mut times = Histogram::new(24);
    for n in 0..1000 {
        times.add(n * 24);
    }
    assert_eq!(times.below(50), 500 * 24);
    // Far over the range of the start.
    times.add(10_000_000);
    assert_eq!(times.longest(), 10_000_000);
    assert_eq!(times.below(100), 10_000_000);
    // A step is below 1/500 of the longest sample.
    let half = times.below(50);
    assert!(half.abs_diff(500 * 24) <= 10_000_000 / 500, "{half}");
}

#[test]
fn the_most_samples_fit_into_one_step() {
    let mut times = Histogram::new(1);
    for _ in 0..u16::MAX - 1 {
        times.add(1);
    }
    times.add(u32::MAX);
    assert_eq!(times.longest(), u32::MAX);
    assert_eq!(times.below(100), u32::MAX);
    assert!(times.below(50) <= u32::MAX / 500);
}
