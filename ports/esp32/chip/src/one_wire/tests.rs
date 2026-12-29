//! The whole way: the driver, a pretended RMT, a line, and sensors that take the times of the line
//! as the datasheet of the DS18B20 has them.

use std::{boxed::Box, cell::RefCell, rc::Rc, vec::Vec};

use auris_one_wire::{Address, Bus, Search, checksum, simulated};

use super::*;
use crate::rmt::{
    RECEIVERS,
    simulated::{Chip, Signal, Traffic, rmt},
};

type Sensors<const N: usize> = Rc<RefCell<simulated::Line<N>>>;

/// How the devices and the wire behave. All in nanoseconds.
#[derive(Clone, Copy)]
struct Wire {
    /// How long the line needs to rise.
    rise: u64,
    /// How long a device holds the line for a 0, from the start of the bit. 15,000 to 60,000.
    zero: u64,
    /// When devices answer a reset, and for how long.
    after: u64,
    answer: u64,
}

const USUAL: Wire = Wire {
    rise: 1_000,
    zero: 30_000,
    after: 30_000,
    answer: 120_000,
};

/// Takes what the master sends apart into resets and bits, checks each time against the datasheet,
/// and lets the devices answer.
fn through<const N: usize>(devices: &Sensors<N>, wire: Wire, sent: Signal) -> Signal {
    let mut devices = devices.borrow_mut();
    let mut seen = Signal::new();
    for pair in sent.chunks(2) {
        let (low, high) = (pair[0], pair.get(1).copied().unwrap_or((true, 0)));
        if low == (true, 0) {
            break;
        }
        assert!(!low.0 && high.0, "each step starts with a low line");
        if low.1 >= 480_000 {
            assert!(low.1 <= 960_000);
            assert_eq!(high.1, 0, "nothing may follow a reset at once");
            let there = devices.reset().is_ok();
            seen.push((false, low.1 + wire.rise));
            if there {
                seen.push((true, wire.after));
                seen.push((false, wire.answer + wire.rise));
            }
            continue;
        }
        // The last level is long enough because the receiver waits longer than that.
        let slot = low.1 + high.1;
        assert!((60_000..=120_000).contains(&slot), "a bit of {slot} ns");
        assert!(high.1 > wire.rise, "no time for the line to rise");
        let one = match low.1 {
            1_000..=15_000 => true,
            60_000..=120_000 => false,
            other => panic!("the line is low for {other} ns"),
        };
        let shown = devices.slot(one);
        let held = if one && !shown { wire.zero } else { low.1 };
        let held = held.max(low.1) + wire.rise;
        seen.push((false, held));
        seen.push((true, slot - held));
    }
    seen.push((true, 0));
    // Two levels that are the same are one.
    let mut line = Signal::new();
    for (high, ns) in seen {
        match line.last_mut() {
            Some(last) if last.0 == high => last.1 += ns,
            _ => line.push((high, ns)),
        }
    }
    line
}

/// The driver as `registers` runs it, but without a pin.
struct Pretended<const N: usize> {
    master: Master<Chip>,
    devices: Sensors<N>,
}

impl<const N: usize> Pretended<N> {
    fn new(bus: u8, devices: [simulated::Device; N], wire: Wire) -> Self {
        let devices = Rc::new(RefCell::new(simulated::Line::new(devices)));
        let mut chip = Chip::default();
        let ears = devices.clone();
        chip.line = Some(Box::new(move |sent| through(&ears, wire, sent)));
        Self {
            master: Master::new(rmt(chip), bus),
            devices,
        }
    }

    fn finish(&mut self) -> Result<u8, Error> {
        let line = !self.devices.borrow().shorted;
        self.master.finish(line)
    }
}

impl<const N: usize> Bus for Pretended<N> {
    fn reset(&mut self) -> Result<(), Error> {
        self.master.start_reset();
        self.finish().map(|_| ())
    }

    fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error> {
        self.master.start_bits(bits, count);
        self.finish()
    }
}

fn sensor(serial: u8) -> simulated::Device {
    simulated::Device::new(0x28, [serial, 2, 3, 4, 5, 6], i16::from(serial) * 16)
}

/// The slowest and the fastest that the datasheet allows, on both buses.
const WIRES: [Wire; 4] = [
    USUAL,
    Wire {
        rise: 0,
        zero: 15_000,
        after: 15_000,
        answer: 60_000,
    },
    Wire {
        rise: 6_000,
        zero: 60_000,
        after: 60_000,
        answer: 240_000,
    },
    Wire {
        rise: 6_000,
        zero: 15_000,
        after: 15_000,
        answer: 285_000,
    },
];

#[test]
fn every_byte_arrives_and_comes_back() {
    for bus in 0..BUSES {
        for wire in WIRES {
            let mut line = Pretended::new(bus, [sensor(1)], wire);
            for byte in 0..=u8::MAX {
                line.reset().unwrap();
                line.write(&[0xCC, 0x4E, byte, !byte, 0x7F]).unwrap();
                line.reset().unwrap();
                line.write(&[0xCC, 0xBE]).unwrap();
                let mut memory = [0; 9];
                line.read(&mut memory).unwrap();
                assert_eq!(memory[2..5], [byte, !byte, 0x7F]);
                assert_eq!(checksum(&memory), 0);
            }
        }
    }
}

/// On the ESP32, a receiver with a higher channel destroyed what a bus was about to send, if its own
/// signal ended at that moment. Two threads with a bus each came across that.
#[test]
fn the_end_of_another_signal_does_not_harm_what_is_sent() {
    for bus in 0..BUSES {
        let own = rmt::ONE_WIRE[usize::from(bus)][1];
        for other in RECEIVERS.into_iter().filter(|other| *other != own) {
            // The line rests for longer than the receiver waits, which is 24,000 cycles.
            let levels = [2_400, 30_000];
            for phase in (0..levels[0] + levels[1]).step_by(19) {
                let mut chip = Chip::default();
                chip.line = Some(Box::new(|sent| sent));
                let mut master = Master::new(rmt(chip), bus);
                master.rmt.receive(other, DIVIDER, BYTE_IDLE);
                let chip = master.rmt.chip();
                chip.play_part(other.number, &[(true, 2_000)]);
                chip.traffic.push(Traffic {
                    channel: other.number,
                    levels,
                    phase,
                    starts: 0,
                });
                master.start_bits(0xA5, 8);
                let result = master.finish(true);
                assert_eq!(result, Ok(0xA5), "bus {bus} beside {other:?} at {phase}");
            }
        }
    }
}

#[test]
fn some_bits_only() {
    let mut line = Pretended::new(0, [], USUAL);
    for count in 1..=8 {
        for bits in [0, 0xFF, 0b1010_0110] {
            let mask = (0xFF >> (8 - count)) as u8;
            assert_eq!(line.exchange(bits, count), Ok(bits & mask));
        }
    }
}

#[test]
fn the_search_works_with_the_real_times() {
    for wire in WIRES {
        let devices = [7, 1, 3, 2].map(sensor);
        let mut expected: Vec<_> = devices.iter().map(|d| d.address()).collect();
        let mut line = Pretended::new(1, devices, wire);
        let (mut search, mut found) = (Search::new(), Vec::new());
        while let Some(address) = search.next(&mut line).unwrap() {
            found.push(address.bytes());
        }
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
        // One of them, by its address.
        let address = Address::new(found[2]).unwrap();
        line.select(Some(&address)).unwrap();
        line.write(&[0x44]).unwrap();
        assert_eq!(line.exchange(1, 1), Ok(1));
    }
}

#[test]
fn a_reset_without_a_right_answer_is_an_error() {
    let mut nobody = Pretended::new(0, [], USUAL);
    assert_eq!(nobody.reset(), Err(Error::NoDevice));
    // The line played by hand.
    let heard = |signal: &'static [(bool, u64)]| {
        let mut chip = Chip::default();
        chip.line = Some(Box::new(move |_| signal.to_vec()));
        let mut master = Master::new(rmt(chip), 0);
        master.start_reset();
        assert!(!master.is_running());
        master.finish(true)
    };
    const LOW: (bool, u64) = (false, 500_000);
    const END: (bool, u64) = (true, 0);
    assert_eq!(heard(&[LOW, END]), Err(Error::NoDevice));
    assert_eq!(heard(&[LOW, (true, 30_000), (false, 100_000), END]), Ok(0));
    for wrong in [
        // Much too early, too late, too short and too long.
        &[LOW, (true, 5_000), (false, 100_000), END][..],
        &[LOW, (true, 200_000), (false, 100_000), END],
        &[LOW, (true, 30_000), (false, 20_000), END],
        &[LOW, (true, 30_000), (false, 450_000), END],
        // Somebody talks on.
        &[
            LOW,
            (true, 30_000),
            (false, 100_000),
            (true, 50_000),
            (false, 10_000),
            END,
        ],
        // The line stays low for longer than the receiver waits.
        &[(false, 700_000), END],
        &[(true, 100_000), (false, 100_000), END],
    ] {
        let signal = Box::leak(wrong.to_vec().into_boxed_slice());
        assert_eq!(heard(signal), Err(Error::Disturbed), "{wrong:?}");
    }
}

#[test]
fn bits_that_are_missing_or_too_many_are_an_error() {
    for count in [0usize, 1, 7, 9, 16] {
        let mut chip = Chip::default();
        chip.line = Some(Box::new(move |_| {
            let mut signal: Signal = [(false, 5_000), (true, 60_000)].repeat(count);
            signal.push((false, 5_000));
            signal.push((true, 0));
            signal
        }));
        let mut master = Master::new(rmt(chip), 1);
        master.start_bits(0xFF, 8);
        // One more than `count`, because of the last one above.
        let expected = if count == 7 {
            Ok(0xFF)
        } else {
            Err(Error::Disturbed)
        };
        assert_eq!(master.finish(true), expected, "{} bits", count + 1);
    }
}

#[test]
fn a_dead_chip_and_a_shorted_line_are_errors() {
    let mut line = Pretended::new(0, [sensor(1)], USUAL);
    line.devices.borrow_mut().shorted = true;
    assert_eq!(line.reset(), Err(Error::Shorted));
    line.devices.borrow_mut().shorted = false;
    assert_eq!(line.reset(), Ok(()));

    line.master.rmt.chip().dead = true;
    line.master.start_bits(0, 8);
    assert!(line.master.is_running());
    assert_eq!(line.finish(), Err(Error::Stuck));
}
