use std::{vec, vec::Vec};

use super::*;
use crate::rmt::simulated::{Chip, Traffic, rmt};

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

/// Worked out by hand: `longest_us` times 80 and 2000 more, divided by 32,765, and rounded up.
#[test]
fn steps_are_as_short_as_the_longest_level_allows() {
    for (longest_us, divider, idle) in [
        (10, 1, 801),
        (384, 1, 30_721),
        (385, 2, 15_401),
        (409, 2, 16_361),
        (12_000, 30, 32_001),
        (20_000, 49, 32_655),
        (98_000, 240, 32_668),
    ] {
        assert_eq!(Scale::new(longest_us), Some(Scale { divider, idle }));
    }
    for longest_us in LONGEST_US {
        let scale = Scale::new(longest_us).unwrap();
        assert!(scale.divider <= 0xFF);
        assert!(scale.ns(scale.idle) >= longest_us * 1000);
        // The end can come this much later, and the length must not start from 0 again until then.
        let room = LONGEST.checked_sub(scale.idle).unwrap() * scale.divider;
        assert!(room >= PUT_OFF, "{longest_us} us has {room} cycles of room");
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
    for longest_us in [10, 100, 384, 385, 409, 20_000, 98_000] {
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

/// With 254 and 255 levels, the hardware reports a full memory, and the signal is whole.
#[test]
fn lost_pulses_are_always_reported() {
    let most = MOST_PULSES as u64;
    assert_eq!(most, 255);
    for count in [1, 2, 253, 254, 255, 256, 257, 258, 300, 511, 512, 700] {
        let mut recorder = recorder(1, 100);
        recorder.play(&alternating((0..count).map(|n| 2_000 + n * 100)));
        let mut buffer = [Pulse::default(); 1000];
        let result = recorder.take(&mut buffer).map(<[_]>::len);
        if count <= most {
            assert_eq!(result, Ok(count as usize));
        } else {
            assert_eq!(result, Err(Error::TooLong), "{count}");
        }
    }
}

/// The receiver of the ESP32 goes on with a signal although it was told to stop. Then the next
/// measurement began with the rest of the last one, or saw nothing at all.
#[test]
fn a_signal_that_was_left_does_not_reach_into_the_next() {
    // Within a level, and with a full memory.
    for levels in [3, 4, 1000] {
        let mut recorder = recorder(0, 20_000);
        let endless = alternating(vec![20_000; levels]);
        recorder.rmt.chip().play_part(0, &endless);
        assert!(recorder.take_wave().is_some());

        recorder.start();
        let mut signal = alternating([12_000, 28_000, 12_000, 28_000]);
        if levels % 2 == 0 {
            // The line was left high, so the first edge is a fall.
            signal.remove(0);
        }
        recorder.rmt.chip().play_part(0, &signal);
        let wave = recorder.take_wave().expect("a new signal");
        let (high, low) = (wave.high_ns, wave.low_ns);
        assert!(high.abs_diff(12_000) <= 613, "{levels}: {wave:?}");
        assert!(low.abs_diff(28_000) <= 613, "{levels}: {wave:?}");
    }
}

/// The ESP32 reported a pulse of the last signal once more.
#[test]
fn a_leftover_of_the_last_signal_is_no_pulse() {
    let mut buffer = [Pulse::default(); 4];
    for high in [false, true] {
        let mut one = recorder(0, 100);
        one.rmt.chip().one_edge(0, high, 1600);
        assert_eq!(one.take(&mut buffer), Ok(&[][..]));
    }
}

/// On the ESP32, a read at the moment at which any receiver writes destroys the word that is read.
#[test]
fn another_receiver_does_not_harm_what_is_read() {
    let sent: Vec<u64> = (0..200).map(|n| 5_000 + n * 100).collect();
    // 40 kHz, and signals that end after 10 us without an edge. The last is quiet only shortly.
    for (levels, longest_us) in [
        ([1_500, 4_500], 100),
        ([1_500, 4_500], 10),
        ([480, 620], 100),
    ] {
        for phase in (0..levels[0] + levels[1]).step_by(37) {
            let mut one = recorder(0, 100);
            one.play(&alternating(sent.clone()));
            let other = rmt::PULSES[1];
            let Scale { divider, idle } = Scale::new(longest_us).unwrap();
            one.rmt.receive(other, divider, idle);
            one.rmt.chip().play_part(other.number, &[(true, 2_000)]);
            one.rmt.chip().traffic.push(Traffic {
                channel: other.number,
                levels,
                phase,
                starts: 0,
            });
            let mut buffer = [Pulse::default(); 200];
            let found = one.take(&mut buffer).unwrap();
            assert_eq!(found.len(), sent.len(), "phase {phase} of {levels:?}");
            for (pulse, ns) in found.iter().zip(&sent) {
                let right = pulse.ns.abs_diff(*ns as u32) <= 13;
                assert!(right, "phase {phase} of {levels:?}: {pulse:?}, not {ns}");
            }
            // The other one still ends when it should.
            assert_eq!(one.rmt.chip().idle(other.number), idle);
        }
    }
}

/// A receiver that has heard nothing yet writes soon after its first edge, and that can come while
/// another one is read.
#[test]
fn a_receiver_that_begins_does_not_harm_what_is_read() {
    let sent: Vec<u64> = (0..60).map(|n| 5_000 + n * 100).collect();
    for starts in (1..6_000).step_by(7) {
        let mut one = recorder(0, 100);
        one.play(&alternating(sent.clone()));
        // The first makes the driver look for long, and the second begins meanwhile.
        let [busy, new] = [rmt::PULSES[1], rmt::ONE_WIRE[0][1]];
        one.rmt.receive(busy, 1, 8000);
        one.rmt.chip().play_part(busy.number, &[(true, 2_000)]);
        one.rmt.receive(new, 80, 100);
        one.rmt.chip().traffic = vec![
            Traffic {
                channel: busy.number,
                levels: [480, 620],
                phase: 0,
                starts: 0,
            },
            Traffic {
                channel: new.number,
                levels: [300, 5_000],
                phase: 0,
                starts,
            },
        ];
        let mut buffer = [Pulse::default(); 60];
        let found = one.take(&mut buffer).unwrap();
        assert_eq!(found.len(), sent.len(), "first edge at {starts}");
        for (pulse, ns) in found.iter().zip(&sent) {
            let right = pulse.ns.abs_diff(*ns as u32) <= 13;
            assert!(right, "first edge at {starts}: {pulse:?}, not {ns}");
        }
    }
}

/// The processor can wait for its bus between the look at the pins and the read. An edge that comes
/// meanwhile makes the look worthless.
#[test]
fn a_late_read_does_not_trust_an_old_look() {
    let sent: Vec<u64> = (0..60).map(|n| 5_000 + n * 100).collect();
    for stall in [100, 300, 600] {
        for phase in (0..6_000).step_by(7) {
            let mut one = recorder(0, 100);
            one.play(&alternating(sent.clone()));
            let other = rmt::PULSES[1];
            one.rmt.receive(other, 1, 8000);
            one.rmt.chip().play_part(other.number, &[(true, 2_000)]);
            one.rmt.chip().stall = stall;
            one.rmt.chip().traffic.push(Traffic {
                channel: other.number,
                levels: [1_500, 4_500],
                phase,
                starts: 0,
            });
            let mut buffer = [Pulse::default(); 60];
            let found = one.take(&mut buffer).unwrap();
            assert_eq!(found.len(), sent.len(), "stall {stall}, phase {phase}");
            for (pulse, ns) in found.iter().zip(&sent) {
                let right = pulse.ns.abs_diff(*ns as u32) <= 13;
                assert!(right, "stall {stall}, phase {phase}: {pulse:?}, not {ns}");
            }
        }
    }
}

/// While one input is read, the end of a signal on another is put off. On the ESP32, a level that was
/// a little longer than the longest one then came out as a pulse of less than 1 us.
#[test]
fn a_level_that_is_too_long_never_looks_like_a_short_one() {
    for longest_us in [
        100, 384, 385, 405, 409, 410, 815, 819, 20_000, 97_970, 98_000,
    ] {
        let scale = Scale::new(longest_us).unwrap();
        let step = scale.ns(1);
        // How far the level is when the read begins, and how much longer it gets, in cycles of 240 MHz.
        for before in (0..1_600).step_by(80) {
            for beyond in [0, 60, 240, 480, 960, 1_440] {
                let mut one = recorder(0, 100);
                one.play(&alternating([5_000; 200]));
                let input = rmt::PULSES[1];
                one.rmt.receive(input, scale.divider, scale.idle);
                let so_far = longest_us * 1000 - before * 1000 / 240;
                let chip = one.rmt.chip();
                chip.play_part(input.number, &[(true, so_far.into())]);
                chip.goes_on(input.number, before + beyond);
                let mut buffer = [Pulse::default(); 200];
                assert_eq!(one.take(&mut buffer).map(<[_]>::len), Ok(200));

                one.rmt.chip().wait_for_end(input.number, before + beyond);
                (one.channel, one.scale) = (input, scale);
                let found = one.take(&mut buffer).unwrap();
                let ns = longest_us * 1000 + beyond * 1000 / 240;
                let whole = |pulse: &Pulse| pulse.high && pulse.ns.abs_diff(ns) <= step + 10;
                assert!(
                    found.is_empty() || found.len() == 1 && whole(&found[0]),
                    "{ns} ns with the longest of {longest_us} us: {found:?}"
                );
            }
        }
    }
}

/// Then the receiver is full, or its filter lets nothing through.
#[test]
fn a_line_that_never_rests_does_not_stop_a_read() {
    let mut one = recorder(0, 100);
    one.play(&alternating([5_000; 5]));
    let other = rmt::PULSES[1];
    one.rmt.receive(other, 1, 8000);
    one.rmt.chip().traffic.push(Traffic {
        channel: other.number,
        levels: [100, 100],
        phase: 0,
        starts: 0,
    });
    let mut buffer = [Pulse::default(); 5];
    assert_eq!(one.take(&mut buffer).map(<[_]>::len), Ok(5));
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
    for levels in [2, 3, 254, 255, 256, 257, 1000] {
        let mut recorder = recorder(0, 100);
        let signal = alternating(vec![4_000; levels]);
        recorder.rmt.chip().play_part(0, &signal);
        let wave = recorder.take_wave().unwrap();
        assert_eq!((wave.high_ns, wave.low_ns), (4_000, 4_000));
    }
    let mut recorder = recorder(0, 100);
    recorder.play(&alternating([4_000]));
    assert!(recorder.has_some());
    assert_eq!(recorder.take_wave(), None);
}
