//! Whole transfers on a simulated bus, bit by bit, with the pretend device that the board test uses
//! too.

use core::cell::Cell;
use std::{vec, vec::Vec};

use embedded_hal::i2c::Operation::{self, Read, Write};

use super::{
    Config, Error,
    timing::Timing,
    transfer::{Hardware, Master, Progress, command, event},
};

#[path = "../../../../../examples/esp32/bus-test/src/device.rs"]
mod device;
use device::{ADDRESS, Device, SIZE};

/// The controller, the lines and everything on them. Commands run at once, inside `start`.
struct Bus {
    time: Cell<u64>,
    device: Device,
    /// Who lets go of each line.
    clock_free: bool,
    data_free: bool,
    device_free: bool,
    /// Something else on the bus pulls a line low until this time.
    clock_held_until: u64,
    data_held_until: u64,
    /// How long the clock line needs to rise when the driver lets it go by hand.
    rise_us: u64,
    /// The driver is interrupted for this long after it next sees a low clock.
    interrupted_us: Cell<u64>,
    /// This many clocks from now, the device holds the clock low for so many microseconds.
    stretch: Option<(u32, u64)>,
    /// The controller does not run any commands and reports nothing.
    dead: bool,
    /// Reported on top of what happens.
    extra_events: u32,
    events: u32,
    unsent: usize,
    /// The last byte before a pause was refused, and this is not reported yet.
    late_refusal: bool,
    received: Vec<u8>,
    lists: Vec<[u32; 3]>,
    clocks_by_hand: u32,
}

impl Bus {
    fn new() -> Self {
        Self {
            time: Cell::new(1_000),
            device: Device::new(),
            clock_free: true,
            data_free: true,
            device_free: true,
            clock_held_until: 0,
            data_held_until: 0,
            rise_us: 0,
            interrupted_us: Cell::new(0),
            stretch: None,
            dead: false,
            extra_events: 0,
            events: 0,
            unsent: 0,
            late_refusal: false,
            received: vec![],
            lists: vec![],
            clocks_by_hand: 0,
        }
    }

    fn clock_is_high(&self) -> bool {
        self.clock_free && self.time.get() >= self.clock_held_until
    }

    /// Tells the device about the lines until it does nothing new.
    fn settle(&mut self) {
        loop {
            let free = self.device.on_change(self.clock_is_high(), self.data());
            if core::mem::replace(&mut self.device_free, free) == free {
                break;
            }
        }
    }

    fn drive(&mut self, clock_free: bool, data_free: bool) {
        // One line after the other, as the controller does.
        self.data_free = data_free;
        self.settle();
        self.clock_free = clock_free;
        self.settle();
    }

    /// One bit. Returns what is on the line, or `None` if the clock was low for too long.
    fn bit(&mut self, value: bool) -> Option<bool> {
        self.drive(false, value);
        if let Some((clocks, us)) = &mut self.stretch {
            if *clocks == 0 {
                self.clock_held_until = self.time.get() + *us;
                self.stretch = None;
            } else {
                *clocks -= 1;
            }
        }
        if !self.clock() && self.clock_held_until > self.time.get() {
            if self.clock_held_until > self.time.get() + 10_000 {
                self.events |= event::TIMEOUT;
                return None;
            }
            self.time.set(self.clock_held_until);
        }
        self.drive(true, value);
        let seen = self.data();
        self.drive(false, value);
        Some(seen)
    }

    /// Returns false if the controller stops at this command.
    fn run(&mut self, command: u32, bytes: &mut impl Iterator<Item = u8>) -> bool {
        if command != command::PAUSE && core::mem::take(&mut self.late_refusal) {
            self.events |= event::NO_ANSWER | event::STOPPED;
            if command == command::START {
                // The controller goes on after its stop. The program may look only after that.
                bytes.for_each(drop);
            }
            return false;
        }
        let count = command & 0xFF;
        match command >> 11 {
            0 => {
                self.drive(true, true);
                self.drive(true, false);
                self.drive(false, false);
            }
            1 => {
                assert!((1..=32).contains(&count) && command & 1 << 8 != 0);
                for nth in 1..=count {
                    let byte = bytes.next().expect("fewer bytes than the command says");
                    for n in (0..8).rev() {
                        let wanted = byte >> n & 1 != 0;
                        match self.bit(wanted) {
                            Some(seen) if seen == wanted => {}
                            Some(_) => {
                                self.events |= event::ARBITRATION_LOST;
                                return false;
                            }
                            None => return false,
                        }
                    }
                    let answer = self.bit(true);
                    match answer {
                        Some(false) => {}
                        Some(true) if nth == count => self.late_refusal = true,
                        Some(true) => {
                            self.events |= event::NO_ANSWER;
                            return false;
                        }
                        None => return false,
                    }
                }
            }
            2 => {
                assert!((1..=32).contains(&count));
                for _ in 0..count {
                    let mut byte = 0;
                    for _ in 0..8 {
                        let Some(bit) = self.bit(true) else {
                            return false;
                        };
                        byte = byte << 1 | u8::from(bit);
                    }
                    self.received.push(byte);
                    if self.bit(command & 1 << 10 != 0).is_none() {
                        return false;
                    }
                }
            }
            3 => {
                self.drive(false, false);
                self.drive(true, false);
                self.drive(true, true);
                self.events |= event::STOPPED;
                return false;
            }
            4 => {
                self.events |= event::PAUSED;
                return false;
            }
            _ => panic!("no such command: {command:#x}"),
        }
        true
    }
}

impl Hardware for Bus {
    fn now(&self) -> u64 {
        self.time.set(self.time.get() + 1);
        self.time.get()
    }

    fn start(&mut self, commands: [u32; 3], bytes: &[u8]) {
        assert!(bytes.len() <= 32);
        assert_eq!(commands[2], command::PAUSE);
        self.events = 0;
        self.received.clear();
        self.lists.push(commands);
        if self.dead {
            return;
        }
        let mut bytes = bytes.iter().copied();
        for command in commands {
            if !self.run(command, &mut bytes) {
                break;
            }
        }
        if self.events & (event::PAUSED | event::STOPPED) != 0 {
            assert!(self.events & event::NO_ANSWER != 0 || bytes.len() == 0);
        }
        self.unsent = bytes.len();
        self.events |= self.extra_events;
    }

    fn events(&self) -> u32 {
        self.events
    }

    fn listen(&mut self) {}

    fn unsent(&self) -> usize {
        self.unsent
    }

    fn take(&mut self, bytes: &mut [u8]) -> bool {
        if self.received.len() < bytes.len() {
            return false;
        }
        assert_eq!(self.received.len(), bytes.len());
        bytes.copy_from_slice(&self.received);
        true
    }

    fn take_lines(&mut self) {
        self.clock_free = false;
        self.settle();
        self.data_free = true;
        self.settle();
    }

    fn give_lines(&mut self) {
        assert!(self.clock_free && self.data_free);
        self.late_refusal = false;
    }

    fn set_clock(&mut self, free: bool) {
        self.clocks_by_hand += u32::from(free);
        self.clock_free = free;
        if free && self.rise_us > 0 {
            self.clock_held_until = self.time.get() + self.rise_us;
        }
        self.settle();
    }

    fn set_data(&mut self, free: bool) {
        self.data_free = free;
        self.settle();
    }

    fn clock(&self) -> bool {
        let high = self.clock_is_high();
        if self.clock_free && !high {
            self.time
                .set(self.time.get() + self.interrupted_us.replace(0));
        }
        high
    }

    fn data(&self) -> bool {
        self.data_free && self.device_free && self.time.get() >= self.data_held_until
    }
}

fn master() -> Master<Bus> {
    let mut bus = Bus::new();
    for (n, byte) in bus.device.memory.iter_mut().enumerate() {
        *byte = (n * 37 + 11) as u8;
    }
    Master::new(bus, Timing::new(Config::default()).unwrap())
}

fn run(master: &mut Master<Bus>, address: u8, operations: &mut [Operation]) -> Result<(), Error> {
    let mut transfer = master.begin(address, operations)?;
    while let Progress::Until(_) = transfer.advance()? {}
    Ok(())
}

/// The bus must work again.
fn check_reading(master: &mut Master<Bus>) {
    let mut bytes = [0; 5];
    run(master, ADDRESS, &mut [Write(&[7]), Read(&mut bytes)]).unwrap();
    assert_eq!(bytes, master.hardware.device.memory[7..12]);
    assert!(master.hardware.clock() && master.hardware.data());
}

#[test]
fn finds_only_the_device_that_is_there() {
    let mut master = master();
    for address in 0..0x80 {
        let found = run(&mut master, address, &mut [Write(&[])]);
        let expected = if address == ADDRESS {
            Ok(())
        } else {
            Err(Error::NoDevice)
        };
        assert_eq!(found, expected);
        assert!(master.hardware.clock() && master.hardware.data());
    }
    assert_eq!(master.hardware.device.starts, 128);
    assert_eq!(master.hardware.device.stops, 128);
    check_reading(&mut master);
}

#[test]
fn writes_and_reads_every_length() {
    let mut master = master();
    for len in 1..150 {
        let sent: Vec<u8> = (0..len).map(|n| (n * 13 + len) as u8).collect();
        run(&mut master, ADDRESS, &mut [Write(&[0]), Write(&sent)]).unwrap();
        let mut got = vec![0; len];
        run(&mut master, ADDRESS, &mut [Write(&[0]), Read(&mut got)]).unwrap();
        // The memory wraps, so only the last bytes at each place are left.
        for (n, byte) in got.iter().enumerate() {
            let last = (n..len).step_by(SIZE).next_back().unwrap();
            assert_eq!(*byte, sent[last]);
        }
    }
    // Each transfer started twice at most, and stopped once.
    assert_eq!(master.hardware.device.starts, 149 * 3);
    assert_eq!(master.hardware.device.stops, 149 * 2);
    assert_eq!(master.hardware.clocks_by_hand, 0);
}

#[test]
fn neighbours_of_the_same_kind_become_one() {
    let mut master = master();
    let (mut a, mut b, mut c) = ([0; 1], [0; 40], [0; 2]);
    let mut operations = [
        Write(&[]),
        Write(&[3]),
        Read(&mut []),
        Read(&mut a),
        Read(&mut b),
        Read(&mut []),
        Write(&[1]),
        Write(&[]),
        Read(&mut c),
    ];
    run(&mut master, ADDRESS, &mut operations).unwrap();
    let memory = master.hardware.device.memory;
    assert_eq!(a, memory[3..4]);
    assert_eq!(b, memory[4..44]);
    assert_eq!(c, memory[1..3]);
    assert_eq!(master.hardware.device.starts, 4);
    assert_eq!(master.hardware.device.stops, 1);
}

#[test]
fn refuses_what_cannot_be_sent() {
    let mut master = master();
    let mut byte = [0];
    let empty: [&mut [Operation]; 3] = [
        &mut [Read(&mut [])],
        &mut [Write(&[1]), Read(&mut []), Read(&mut [])],
        &mut [Read(&mut byte), Write(&[1]), Read(&mut [])],
    ];
    for operations in empty {
        assert_eq!(run(&mut master, ADDRESS, operations), Err(Error::EmptyRead));
    }
    let address = run(&mut master, 0x80 | ADDRESS, &mut [Write(&[])]);
    assert_eq!(address, Err(Error::Address));
    assert_eq!(run(&mut master, ADDRESS, &mut []), Ok(()));
    assert!(master.hardware.lists.is_empty());
}

#[test]
fn device_that_accepts_no_more() {
    for accepts in [0, 1, 5, 31, 32, 33, 60, 63, 69] {
        let mut master = master();
        master.hardware.device.accepts = accepts;
        let result = run(&mut master, ADDRESS, &mut [Write(&[0; 70])]);
        assert_eq!(result, Err(Error::Refused));
        master.hardware.device.accepts = 100;
        check_reading(&mut master);
    }
}

/// The simulated controller reports a refused last byte only with the next step, whatever that is,
/// as the ESP32 does.
#[test]
fn late_refusals_belong_to_the_step_before() {
    let mut byte = [0];
    let nobody: [&mut [Operation]; 3] = [
        &mut [Write(&[])],
        &mut [Write(&[1, 2])],
        &mut [Read(&mut byte)],
    ];
    for operations in nobody {
        let mut master = master();
        let result = run(&mut master, ADDRESS + 1, operations);
        assert_eq!(result, Err(Error::NoDevice));
        check_reading(&mut master);
    }
    // The next step is a new start, which expects an answer too.
    let mut master = master();
    master.hardware.device.accepts = 0;
    let result = run(&mut master, ADDRESS, &mut [Write(&[1]), Read(&mut byte)]);
    assert_eq!(result, Err(Error::Refused));
    master.hardware.device.accepts = 100;
    check_reading(&mut master);
    // The driver's own refusal of the last byte that it reads is none of these.
    let mut operations = [Read(&mut byte), Write(&[1])];
    run(&mut master, ADDRESS, &mut operations).unwrap();
    master.hardware.device.accepts = 0;
    let result = run(&mut master, ADDRESS, &mut operations);
    assert_eq!(result, Err(Error::Refused));
}

/// As after a reset of the master in the middle of a read.
#[test]
fn frees_a_device_that_hangs_in_a_byte() {
    for byte in [0x00, 0x01, 0x80, 0xAA, 0x55, 0xFE, 0xFF] {
        for (clocks, clock_free) in (0..18).map(|n| (n / 2, n % 2 == 0)) {
            let mut master = master();
            master.hardware.device.memory[0] = byte;
            let bus = &mut master.hardware;
            bus.run(command::START, &mut core::iter::empty());
            bus.run(command::write(1), &mut [ADDRESS << 1 | 1].into_iter());
            for _ in 0..clocks {
                bus.bit(true);
            }
            // If the clock is still low, the device has not even shown its next bit, so it needs a
            // clock more: 9 for a whole byte of zeros.
            bus.drive(clock_free, true);
            let hangs = !bus.data();
            check_reading(&mut master);
            assert!(!hangs || master.hardware.clocks_by_hand > 0);
        }
    }
}

#[test]
fn reports_lines_that_stay_low() {
    let mut master = master();
    master.hardware.data_held_until = u64::MAX;
    for _ in 0..2 {
        let result = run(&mut master, ADDRESS, &mut [Write(&[])]);
        assert_eq!(result, Err(Error::DataStuck));
    }
    master.hardware.data_held_until = 0;
    // The line is free now, but the device may still be in the middle of something.
    let before = master.hardware.clocks_by_hand;
    check_reading(&mut master);
    assert!(master.hardware.clocks_by_hand > before);

    master.hardware.clock_held_until = u64::MAX;
    for _ in 0..2 {
        let before = master.hardware.time.get();
        let result = run(&mut master, ADDRESS, &mut [Write(&[])]);
        assert_eq!(result, Err(Error::ClockStuck));
        let took = master.hardware.time.get() - before;
        assert!((10_000..10_100).contains(&took));
    }
    master.hardware.clock_held_until = 0;
    check_reading(&mut master);
    // Nothing was sent while a line was low.
    assert_eq!(master.hardware.device.starts, 4);
}

/// The clock rises while something else has the processor, for longer than a device may stretch.
#[test]
fn interrupted_while_the_clock_rises() {
    let mut master = master();
    master.hardware.rise_us = 3;
    master.hardware.interrupted_us.set(20_000);
    let result = run(&mut master, ADDRESS + 1, &mut [Write(&[])]);
    assert_eq!(result, Err(Error::NoDevice));
    assert_eq!(master.hardware.interrupted_us.get(), 0);
}

#[test]
fn data_line_that_goes_low_during_a_transfer() {
    let mut master = master();
    let mut operations = [Write(&[0xFF])];
    let mut transfer = master.begin(ADDRESS, &mut operations).unwrap();
    // Nothing else can run in between here, so this stands for the controller's report.
    transfer.master_mut().hardware.events = event::ARBITRATION_LOST;
    assert_eq!(transfer.advance(), Err(Error::ArbitrationLost));
    assert_eq!(transfer.advance(), Ok(Progress::Done));
    drop(transfer);
    check_reading(&mut master);
}

#[test]
fn device_that_stretches_the_clock() {
    for clocks in 0..30 {
        let mut master = master();
        let mut bytes = [0; 2];
        master.hardware.stretch = Some((clocks, 9_000));
        let before = master.hardware.time.get();
        run(&mut master, ADDRESS, &mut [Write(&[5]), Read(&mut bytes)]).unwrap();
        assert!(master.hardware.time.get() - before > 9_000);
        assert_eq!(bytes, master.hardware.device.memory[5..7]);

        // Longer than the controller allows, but the clock is free again soon after.
        master.hardware.stretch = Some((clocks, 11_000));
        let result = run(&mut master, ADDRESS, &mut [Write(&[5]), Read(&mut bytes)]);
        assert_eq!(result, Err(Error::ClockStuck));
        master.hardware.clock_held_until = 0;
        check_reading(&mut master);
    }
}

#[test]
fn controller_that_does_nothing() {
    let mut master = master();
    master.hardware.dead = true;
    let before = master.hardware.time.get();
    let result = run(&mut master, ADDRESS, &mut [Write(&[1])]);
    assert_eq!(result, Err(Error::Timeout));
    assert!(master.hardware.time.get() - before < 25_000);
    master.hardware.dead = false;
    check_reading(&mut master);
}

/// Every byte may take its time on the wire and one stretch, and so may the stop.
#[test]
fn steps_get_enough_time() {
    let mut master = master();
    let Timing {
        byte_us,
        stretch_us,
        ..
    } = master.timing;
    let mut operations = [Write(&[0; 32])];
    let mut transfer = master.begin(ADDRESS, &mut operations).unwrap();
    // The address has run. Now the 32 bytes, then the stop, which is as long as a byte at most.
    for bytes in [32, 1] {
        transfer.master_mut().hardware.dead = true;
        let events = transfer.master_mut().hardware.events;
        assert_ne!(events, 0);
        transfer.one_step();
        let now = transfer.master_mut().hardware.time.get();
        let Ok(Progress::Until(until)) = transfer.advance() else {
            panic!("a dead controller finished a step");
        };
        // Twice the time on the wire, because the clock rises slowly.
        assert!(until - now >= bytes * u64::from(2 * byte_us + stretch_us));
        // The controller reports the end after all.
        transfer.master_mut().hardware.events = event::PAUSED;
    }
}

/// The clock is low during a pause. If the program goes on late, the controller may call that a
/// timeout, but nothing is wrong.
#[test]
fn timeout_in_a_pause_does_not_count() {
    let mut master = master();
    master.hardware.extra_events = event::TIMEOUT;
    check_reading(&mut master);
    assert_eq!(master.hardware.clocks_by_hand, 0);
}

/// Both lines can be high at that moment, so they do not show that a transfer still runs.
#[test]
fn forgotten_transfer_that_still_runs() {
    let mut master = master();
    master.hardware.dead = true;
    let mut operations = [Write(&[1])];
    core::mem::forget(master.begin(ADDRESS, &mut operations).unwrap());
    master.hardware.dead = false;
    assert!(master.hardware.clock() && master.hardware.data());
    check_reading(&mut master);
    assert!(master.hardware.clocks_by_hand > 0);
}

#[test]
fn transfers_that_are_dropped_or_forgotten() {
    for steps in 0..6 {
        for forget in [false, true] {
            let mut master = master();
            let mut bytes = [0; 40];
            let mut operations = [Write(&[0]), Read(&mut bytes)];
            let mut transfer = master.begin(ADDRESS, &mut operations).unwrap();
            for _ in 0..steps {
                transfer.one_step();
            }
            if forget {
                core::mem::forget(transfer);
            } else {
                drop(transfer);
                assert!(master.hardware.clock() && master.hardware.data());
            }
            check_reading(&mut master);
        }
    }
}
