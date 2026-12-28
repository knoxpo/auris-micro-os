//! With a controller that works as chapter 28 of the manual says: a counter for each timer, and two
//! numbers that it is compared with. A new duty behaves as measured on an ESP32 of revision 3.1.

use std::vec::Vec;

use super::*;

#[derive(Default)]
struct Controller {
    registers: std::collections::BTreeMap<usize, u32>,
    /// What each output compares with since its last period began.
    duty: [u32; 8],
    level: [bool; 8],
    /// Whether the fade that brought the last duty is still on. A new duty is lost meanwhile.
    fading: [bool; 8],
}

impl Block for Controller {
    fn read(&self, offset: usize) -> u32 {
        self.registers.get(&offset).copied().unwrap_or(0)
    }

    fn write(&mut self, offset: usize, value: u32) {
        assert!(offset < 0x160, "nothing here uses the slow half");
        assert!(offset.is_multiple_of(4));
        self.registers.insert(offset, value);
        if offset < 0xA0 && offset % 0x14 == 0x0C && value >> 31 == 0 {
            self.fading[offset / 0x14] = false;
        }
    }

    fn change(&mut self, _: usize, _: u32, _: u32) {
        unreachable!("nothing here is shared")
    }
}

impl Controller {
    /// Runs an output for one period. Returns the steps in which it was high, and how many edges
    /// there were.
    fn period(&mut self, output: usize) -> (u32, u32) {
        let at = 0x14 * output;
        let config = self.read(at);
        let timer = self.read(0x140 + 8 * (config & 3) as usize);
        assert_eq!(timer & 3 << 23, 0, "the timer is halted");
        let fade = self.read(at + 0x0C);
        if self.fading[output] {
            self.write(at + 0x0C, fade & !(1 << 31));
        } else if fade >> 31 != 0 {
            assert_eq!(fade & 0x3FF, 0, "the duty would change by itself");
            self.duty[output] = self.read(at + 0x08) >> 4;
            self.fading[output] = true;
        }
        let start = self.read(at + 0x04);
        assert_ne!(self.duty[output], 0, "start and end at once");
        let (mut high, mut edges) = (0, 0);
        for count in 0..1u32 << (timer & 0x1F) {
            let before = self.level[output];
            if count == start {
                self.level[output] = true;
            }
            if count == start + self.duty[output] {
                self.level[output] = false;
            }
            if config & 1 << 2 == 0 {
                self.level[output] = config & 1 << 3 != 0;
            }
            high += u32::from(self.level[output]);
            edges += u32::from(before != self.level[output]);
        }
        (high, edges)
    }
}

fn channel(output: u8, timer: u8, frequency_hz: u32) -> Channel<Controller> {
    Channel {
        block: Controller::default(),
        output,
        timer,
        timing: Timing::new(frequency_hz).unwrap(),
    }
}

/// Worked out by hand: 80 MHz / (divider / 256 * 2^bits).
#[test]
fn registers_of_known_frequencies() {
    for (hz, divider, bits, real) in [
        // 80e6 * 256 / (10 * 32768) = 62500, so 244.140625
        (10, 62_500, 15, 10_000),
        (50, 12_500, 15, 50_000),
        (1000, 625, 15, 1_000_000),
        // 80e6 * 256 / (25000 * 2048) = 400, so 1.5625
        (25_000, 400, 11, 25_000_000),
        (40_000, 500, 10, 40_000_000),
    ] {
        let timing = Timing::new(hz).unwrap();
        assert_eq!((timing.divider, timing.bits), (divider, bits), "{hz} Hz");
        assert_eq!(timing.millihertz(), real);
        // Bit 25: the 80 MHz clock. Bits 5 to 22: the divider.
        assert_eq!(timing.register(), 0x0200_0000 | divider << 5 | bits);
    }
}

#[test]
fn every_frequency_is_close_and_has_enough_steps() {
    for hz in FREQUENCIES_HZ {
        let timing = Timing::new(hz).unwrap();
        let error = (i64::from(timing.millihertz()) - i64::from(hz) * 1000).abs();
        assert!(error * 500 <= i64::from(hz) * 1000, "{hz} Hz");
        assert!(timing.steps() >= 1024, "{hz} Hz");
        assert!((256..1 << 18).contains(&timing.divider), "{hz} Hz");
        // One step more would be too fast for the clock.
        let more = Timing {
            bits: timing.bits + 1,
            ..timing
        };
        assert!(timing.bits == 15 || more.millihertz() < hz * 1000);
    }
    for hz in [0, 9, 40_001, u32::MAX] {
        assert_eq!(Timing::new(hz), None);
    }
}

#[test]
fn every_duty_is_right_from_the_next_period_on() {
    let mut pwm = channel(3, 2, 40_000);
    assert!(pwm.start(true));
    let mut before = 0;
    for duty in [0, 1, 511, 512, 1023, 1024, 1, 0, 1024, 0] {
        pwm.set(duty);
        let (high, edges) = pwm.block.period(3);
        assert_eq!(high, u32::from(duty));
        if duty == before {
            assert_eq!(edges, 0);
        }
        // In the middle of a steady signal, there is a pulse or none at all.
        let again = pwm.block.period(3);
        let pulse = !matches!(duty, 0 | 1024);
        assert_eq!(again, (u32::from(duty), if pulse { 2 } else { 0 }));
        before = duty;
    }
}

/// The ESP32 lost such a duty for good, before the driver ended the fade itself.
#[test]
fn a_duty_counts_also_right_after_another_one() {
    let mut pwm = channel(3, 2, 40_000);
    assert!(pwm.start(true));
    for periods in [0, 1, 2, 3] {
        for duty in [500, 200, 900, 350] {
            pwm.set(duty);
            for _ in 0..periods {
                assert_eq!(pwm.block.period(3).0, u32::from(duty), "{periods} periods");
            }
        }
    }
}

#[test]
fn a_duty_above_the_maximum_is_the_maximum() {
    let mut pwm = channel(0, 0, 40_000);
    pwm.start(true);
    pwm.set(u16::MAX);
    assert_eq!(pwm.block.read(0x08), 1024 << 4);
    assert_eq!(pwm.block.period(0).0, 1024);
}

/// With the pin still at rest, whatever the block did before.
#[test]
fn an_output_starts_off() {
    let mut pwm = channel(7, 3, 1000);
    pwm.block.level[7] = true;
    pwm.block.write(0x14 * 7 + 4, 99);
    assert!(pwm.start(true));
    assert_eq!(pwm.block.period(7).0, 0);
    let all: Vec<_> = pwm.block.registers.keys().copied().collect();
    let own = 0x14 * 7;
    assert_eq!(all, [own, own + 4, own + 8, own + 12, 0x140 + 8 * 3]);
}

#[test]
fn a_second_output_does_not_disturb_the_timer() {
    let mut first = channel(0, 1, 1000);
    assert!(first.start(true));
    first.set(100);
    let mut second = channel(1, 1, 1000);
    second.block = first.block;
    let timer = second.block.registers[&0x148];
    assert!(second.start(false));
    assert_eq!(second.block.registers[&0x148], timer);
    second.set(200);
    assert_eq!(second.block.period(0).0, 100);
    assert_eq!(second.block.period(1).0, 200);

    let mut other = channel(2, 1, 1001);
    other.block = second.block;
    assert!(!other.start(false), "one timer has one frequency");
    assert_eq!(other.block.read(0x148), timer);
}

#[test]
fn outputs_and_timers_have_their_users() {
    let (users, first) = claim(0, 0, 0).unwrap();
    assert!(first);
    assert_eq!(claim(users, 0, 1), None, "the output is taken");
    let (users, first) = claim(users, 7, 0).unwrap();
    assert!(!first, "somebody has timer 0");
    let (users, first) = claim(users, 3, 3).unwrap();
    assert!(first);
    assert_eq!(users, 0x1000_4001);
}

#[test]
fn signals_of_the_manual() {
    assert_eq!((signal(0), signal(7)), (71, 78));
}
