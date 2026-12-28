use std::{vec, vec::Vec};

use super::*;
use crate::rmt::simulated::{Chip, Overflow, rmt};

fn recorder(input: u8, longest_us: u32) -> Recorder<Chip> {
    let scale = Scale::new(longest_us).unwrap();
    let mut recorder = Recorder::new(rmt(Chip::default()), input, scale);
    recorder.start();
    recorder
}

impl Recorder<Chip> {
    fn play(&mut self, signal: &[(bool, u64)]) {
        let channel = self.channel.number;
        self.rmt.chip().play(channel, signal);
    }
}

/// Levels that alternate, starting with high, and one more that stays.
fn alternating(levels: impl IntoIterator<Item = u64>) -> Vec<(bool, u64)> {
    let mut high = false;
    let mut next = |ns| {
        high = !high;
        (high, ns)
    };
    let mut signal: Vec<_> = levels.into_iter().map(&mut next).collect();
    signal.push(next(0));
    signal
}

/// Worked out by hand: `longest_us` times 80, divided by 32,767, and rounded up.
#[test]
fn steps_are_as_short_as_the_longest_level_allows() {
    for (longest_us, divider, idle) in [
        (10, 1, 801),
        (409, 1, 32_721),
        (410, 2, 16_401),
        (12_000, 30, 32_001),
        (20_000, 49, 32_655),
        (98_000, 240, 32_668),
    ] {
        assert_eq!(Scale::new(longest_us), Some(Scale { divider, idle }));
    }
    for longest_us in LONGEST_US {
        let scale = Scale::new(longest_us).unwrap();
        assert!(scale.divider <= 0xFF && scale.idle <= LONGEST);
        assert!(scale.ns(scale.idle) >= longest_us * 1000);
    }
    assert_eq!(Scale::new(9), None);
    assert_eq!(Scale::new(98_001), None);
    // 32,767 * 240 * 12.5
    assert_eq!(Scale::new(98_000).unwrap().ns(LONGEST), 98_301_000);
}

#[test]
fn a_remote_control_is_measured() {
    // The start of a common remote control, and two bits.
    let sent = [9_000_000, 4_500_000, 560_000, 560_000, 560_000, 1_690_000];
    for input in 0..INPUTS {
        let mut recorder = recorder(input, 12_000);
        assert!(recorder.is_running());
        recorder.play(&alternating(sent));
        assert!(!recorder.is_running());
        let mut buffer = [Pulse::default(); 6];
        let found = recorder.take(&mut buffer).unwrap();
        assert_eq!(found.len(), 6);
        for (n, (pulse, ns)) in found.iter().zip(sent).enumerate() {
            assert_eq!(pulse.high, n % 2 == 0);
            // 30 cycles of 12.5 ns.
            assert!(pulse.ns.abs_diff(ns as u32) <= 375, "{pulse:?}");
        }
        assert_eq!(found[0].us(), 9000);
    }
}

#[test]
fn every_length_is_right_to_one_step() {
    for longest_us in [10, 100, 409, 410, 20_000, 98_000] {
        let step = Scale::new(longest_us).unwrap().ns(1);
        for ns in [1_100, 5_000, longest_us * 500, longest_us * 1000] {
            let mut recorder = recorder(0, longest_us);
            recorder.play(&alternating([u64::from(ns)]));
            let mut buffer = [Pulse::default(); 1];
            let found = recorder.take(&mut buffer).unwrap();
            assert_eq!(found.len(), 1, "{ns} ns of {longest_us} us");
            assert!(found[0].ns.abs_diff(ns) <= step, "{ns} ns: {found:?}");
        }
    }
}

#[test]
fn a_longer_level_is_the_end_and_noise_is_ignored() {
    let mut buffer = [Pulse::default(); 8];
    let mut one = recorder(0, 100);
    one.play(&alternating([50_000, 200_000, 50_000]));
    assert_eq!(one.take(&mut buffer).unwrap().len(), 1);

    let mut one = recorder(0, 100);
    one.play(&alternating([50_000, 900, 20_000]));
    let found = one.take(&mut buffer).unwrap();
    assert_eq!((found.len(), found[0].us()), (1, 71));

    // A pin that changes once and stays has no level with a length.
    let mut one = recorder(0, 100);
    one.play(&[(true, 0)]);
    assert_eq!(one.take(&mut buffer), Ok(&[][..]));
}

/// Whatever the hardware does when its memory is full.
#[test]
fn lost_pulses_are_always_reported() {
    let most = MOST_PULSES as u64;
    assert_eq!(most, 255);
    for overflow in [
        Overflow::StopsAndFails,
        Overflow::WrapsAndFails,
        Overflow::IsSilent,
        Overflow::PretendsAnEnd,
    ] {
        for count in [most - 1, most, most + 1, most + 2, 300, 511, 512, 700] {
            let mut recorder = recorder(1, 100);
            recorder.rmt.chip().overflow = overflow;
            recorder.play(&alternating((0..count).map(|n| 2_000 + n * 100)));
            let mut buffer = [Pulse::default(); 1000];
            let result = recorder.take(&mut buffer).map(<[_]>::len);
            if count <= most {
                assert_eq!(result, Ok(count as usize), "{overflow:?}");
            } else {
                assert_eq!(result, Err(Error::TooLong), "{overflow:?} {count}");
            }
        }
    }
}

#[test]
fn a_small_buffer_gives_no_half_signal() {
    for (room, expected) in [
        (0, Err(Error::TooLong)),
        (4, Err(Error::TooLong)),
        (5, Ok(5)),
        (6, Ok(5)),
    ] {
        let mut recorder = recorder(0, 100);
        recorder.play(&alternating([5_000; 5]));
        let mut buffer = vec![Pulse::default(); room];
        assert_eq!(recorder.take(&mut buffer).map(<[_]>::len), expected);
    }
}

#[test]
fn silence_and_an_endless_signal_are_no_signal() {
    let mut buffer = [Pulse::default(); 300];
    let mut one = recorder(0, 100);
    assert!(!one.has_some());
    assert_eq!(one.take(&mut buffer), Err(Error::TimedOut));

    one.start();
    let signal = alternating([5_000; 10]);
    one.rmt.chip().play_part(0, &signal);
    assert!(one.is_running() && one.has_some());
    assert_eq!(one.take(&mut buffer), Err(Error::TimedOut));

    // What was there is gone, and the next signal is whole.
    one.start();
    assert!(!one.has_some());
    one.play(&alternating([7_000]));
    let found = one.take(&mut buffer).unwrap();
    assert_eq!((found.len(), found[0].us()), (1, 7));
}

#[test]
fn a_wave_is_the_average_of_its_periods() {
    // 25 kHz, 30 % on, and one longer and one shorter period.
    let mut levels = vec![12_000, 28_000];
    levels.extend([13_000, 28_000, 11_000, 28_000]);
    for high_first in [true, false] {
        let mut recorder = recorder(0, 20_000);
        let mut signal = alternating(levels.clone());
        if !high_first {
            for level in &mut signal {
                level.0 = !level.0;
            }
        }
        recorder.rmt.chip().play_part(0, &signal);
        assert!(recorder.has_some());
        let wave = recorder.take_wave().unwrap();
        let (one, other) = if high_first {
            (wave.high_ns, wave.low_ns)
        } else {
            (wave.low_ns, wave.high_ns)
        };
        assert!(one.abs_diff(12_000) <= 613 && other.abs_diff(28_000) <= 613);
    }
    let wave = Wave {
        high_ns: 10_000,
        low_ns: 30_000,
    };
    assert_eq!((wave.period_ns(), wave.millihertz()), (40_000, 25_000_000));
}

#[test]
fn a_wave_works_in_a_full_memory_and_needs_a_whole_period() {
    for overflow in [
        Overflow::StopsAndFails,
        Overflow::WrapsAndFails,
        Overflow::IsSilent,
    ] {
        let mut recorder = recorder(0, 100);
        recorder.rmt.chip().overflow = overflow;
        recorder
            .rmt
            .chip()
            .play_part(0, &alternating([4_000; 1000]));
        let wave = recorder.take_wave().unwrap();
        assert_eq!((wave.high_ns, wave.low_ns), (4_000, 4_000));
    }
    let mut recorder = recorder(0, 100);
    recorder.play(&alternating([4_000]));
    assert!(recorder.has_some());
    assert_eq!(recorder.take_wave(), None);
}
