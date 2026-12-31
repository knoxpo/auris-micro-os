//! The histogram of `auris::bench`, which itself is only there on the chip.
#![deny(unsafe_code)]

#[path = "../src/bench/histogram.rs"]
mod histogram;

use histogram::Histogram;

#[test]
fn the_median_and_the_longest_come_out() {
    let mut times = Histogram::new();
    for _ in 0..98 {
        times.add(100);
    }
    times.add(200);
    times.add(5000);
    // The end of the step from 100 to 102.
    assert_eq!(times.below(50), 102);
    assert_eq!(times.below(99), 204);
    assert_eq!(times.below(100), 5000);
    assert_eq!(times.longest(), 5000);
}

#[test]
fn one_huge_sample_leaves_the_median_as_it_was() {
    // 400 ns at 240 MHz, and a preemption of 125 us, 10 ms or 1 s.
    for long in [30_000, 2_400_000, 240_000_000, u32::MAX] {
        let mut times = Histogram::new();
        for _ in 0..9998 {
            times.add(96);
        }
        // So that the longest does not cut the end of the step of the others.
        times.add(200);
        let before = (times.below(50), times.below(99));
        assert_eq!(before, (98, 98));
        times.add(long);
        assert_eq!((times.below(50), times.below(99)), before, "{long}");
        assert_eq!(times.below(100), long);
    }
}

#[test]
fn every_time_is_rounded_up_by_at_most_one_part_in_32() {
    let near = |n: u32| [(1u32 << n) - 1, 1 << n, (1 << n) + 1, 3 << (n - 1)];
    for time in (0..200).chain((2..31).flat_map(near)).chain([u32::MAX - 1]) {
        let mut times = Histogram::new();
        times.add(time);
        times.add(u32::MAX);
        let said = times.below(50);
        assert!(
            said > time && said - time <= time / 32 + 1,
            "{time}: {said}"
        );
    }
}

#[test]
fn the_most_samples_fit_into_one_step() {
    let mut times = Histogram::new();
    for _ in 0..u16::MAX - 1 {
        times.add(1);
    }
    times.add(u32::MAX);
    assert_eq!(times.longest(), u32::MAX);
    assert_eq!(times.below(100), u32::MAX);
    assert_eq!(times.below(50), 2);
}
