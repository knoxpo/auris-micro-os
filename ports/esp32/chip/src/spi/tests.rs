//! Whole transactions on a simulated controller, edge by edge. The devices only know their mode from
//! their own datasheet, so a wrong setting of the controller gives them wrong bits.

use core::{
    cell::{Cell, RefCell},
    convert::Infallible,
};
use std::{rc::Rc, vec, vec::Vec};

use embedded_hal::{
    digital::{ErrorType, OutputPin},
    spi::{
        Error as _, ErrorKind,
        Operation::{self, DelayNs, Read, Transfer, TransferInPlace, Write},
    },
};

use super::{
    BUFFER, Bus, Error, FREQUENCIES_HZ, Settings, Wait,
    transfer::{
        BOTH_WAYS, CHANGE_ON_RISE, DONE, Hardware, IDLE_HIGH, INTERRUPT, Master, SPARE_US, SPIN_US,
        START, at, silent,
    },
};

/// Cycles of 80 MHz in a microsecond.
const US: u64 = 80;

struct Device {
    mode: u8,
    selected: bool,
    /// Bits that it took and gave since it was selected.
    taken: usize,
    given: usize,
    out: bool,
    /// All that it has heard, one list for each time it was selected.
    heard: Vec<Vec<u8>>,
    /// What it says, from the start each time. Zeros after that.
    says: Vec<u8>,
}

impl Device {
    fn new(mode: u8) -> Self {
        Self {
            mode,
            selected: false,
            taken: 0,
            given: 0,
            out: true,
            heard: vec![],
            says: vec![],
        }
    }

    fn next_bit(&mut self) {
        let byte = self.says.get(self.given / 8).copied().unwrap_or(0);
        self.out = byte >> (7 - self.given % 8) & 1 != 0;
        self.given += 1;
    }

    fn select(&mut self, on: bool, clock: bool) {
        assert_ne!(self.selected, on, "selected twice");
        self.selected = on;
        assert_eq!(clock, self.mode >= 2, "the clock is not at its idle level");
        if on {
            self.heard.push(vec![]);
            (self.taken, self.given) = (0, 0);
            if self.mode & 1 == 0 {
                self.next_bit();
            }
        } else {
            assert_eq!(self.taken % 8, 0, "half a byte");
        }
    }

    /// The clock has just changed.
    fn edge(&mut self, clock: bool, mosi: bool) {
        if !self.selected {
            return;
        }
        // CPHA = 0 reads with the first edge of each clock, and CPHA = 1 with the second.
        let first = clock != (self.mode >= 2);
        if first == (self.mode & 1 == 0) {
            let heard = self.heard.last_mut().unwrap();
            if self.taken.is_multiple_of(8) {
                heard.push(0);
            }
            let byte = heard.last_mut().unwrap();
            *byte = *byte << 1 | u8::from(mosi);
            self.taken += 1;
        } else {
            self.next_bit();
        }
    }
}

/// The controller, the lines and the devices.
struct World {
    /// In cycles.
    time: u64,
    registers: [u32; 0xC0 / 4],
    clock: bool,
    devices: Vec<Device>,
    /// When the running transfer ends.
    ends: Option<u64>,
    /// The controller takes a new idle level only when a transfer starts.
    late_idle: bool,
    /// The controller does nothing from now on, until a reset.
    dead: bool,
    /// This many transfers from now, it dies.
    dies_after: Option<u32>,
    restarts: u32,
    selected_at: u64,
    last_edge: u64,
    transfers: Vec<usize>,
    /// How often the thread slept until an interrupt, and for how long it paused.
    slept: u32,
    paused: Vec<u32>,
    /// `wait` returns this often without a reason.
    false_alarms: u32,
    /// The thread is held up for this long once it has started a transfer and knows its limit.
    held_up: u64,
    /// How often it has asked for the time since then.
    asked: u32,
    /// How often it has looked whether a transfer has ended.
    looked: Cell<u32>,
}

/// The settings of the controller after a reset, as far as the manual has them.
fn after_reset() -> [u32; 0xC0 / 4] {
    let mut registers = [0; 0xC0 / 4];
    registers[at::CLOCK / 4] = 0x8000_3043;
    registers[at::USER / 4] = 0x8000_0040;
    registers[at::DELAYS / 4] = 0x11;
    registers[at::PIN / 4] = 6;
    registers
}

impl World {
    fn new(modes: &[u8]) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            time: 1000 * US,
            registers: after_reset(),
            clock: false,
            devices: modes.iter().map(|&mode| Device::new(mode)).collect(),
            ends: None,
            late_idle: false,
            dead: false,
            dies_after: None,
            restarts: 0,
            selected_at: 0,
            last_edge: 0,
            transfers: vec![],
            slept: 0,
            paused: vec![],
            false_alarms: 0,
            held_up: 0,
            asked: 0,
            looked: Cell::new(0),
        }))
    }

    fn register(&self, offset: usize) -> u32 {
        self.registers[offset / 4]
    }

    /// Ends the transfer if its time has come.
    fn advance(&mut self, cycles: u64) {
        self.time += cycles;
        if self.ends.is_some_and(|end| end <= self.time) {
            self.ends = None;
            self.registers[at::SLAVE / 4] |= DONE;
            self.registers[at::COMMAND / 4] &= !START;
        }
    }

    fn set_clock(&mut self, level: bool, mosi: bool) {
        if self.clock != level {
            self.clock = level;
            for device in &mut self.devices {
                device.edge(level, mosi);
            }
        }
    }

    fn selected(&self) -> Option<&Device> {
        let mut selected = self.devices.iter().filter(|d| d.selected);
        let first = selected.next();
        assert!(selected.next().is_none(), "two devices at once");
        first
    }

    fn miso(&self) -> bool {
        // The pull-up of the pin.
        self.selected().is_none_or(|device| device.out)
    }

    /// Runs a whole transfer, as section 20 of the manual describes the registers.
    fn start(&mut self) {
        assert!(self.ends.is_none(), "started twice");
        assert_eq!(
            self.register(at::SLAVE) & DONE,
            0,
            "the last end is still there"
        );
        if self.dies_after == Some(0) {
            self.dead = true;
        }
        self.dies_after = self.dies_after.map(|left| left.saturating_sub(1));
        if self.dead {
            return;
        }
        let clock = self.register(at::CLOCK);
        let [before, count, high, low] =
            [clock >> 18, clock >> 12 & 63, clock >> 6 & 63, clock & 63].map(|n| u64::from(n) + 1);
        assert!(clock >> 31 == 0 && count >= 2);
        // The manual gives both of these.
        assert_eq!((high, low), (count / 2, count));
        let period = before * count;

        let user = self.register(at::USER);
        assert_eq!(user & !CHANGE_ON_RISE, BOTH_WAYS);
        let on_rise = user & CHANGE_ON_RISE != 0;
        // The input has to be half a clock late, whichever edge the data changes with.
        let delays = self.register(at::DELAYS);
        assert_eq!(delays, if on_rise { 1 << 16 } else { 2 << 16 });
        let pin = self.register(at::PIN);
        assert_eq!(pin & !IDLE_HIGH, 7, "a chip select of the controller is on");
        let idle = pin & IDLE_HIGH != 0;

        let bits = self.register(at::BITS_OUT) + 1;
        assert_eq!(bits, self.register(at::BITS_IN) + 1);
        assert!(bits.is_multiple_of(8) && bits <= 8 * BUFFER as u32);
        self.transfers.push(bits as usize / 8);

        self.set_clock(idle, true);
        if self.selected().is_some() {
            assert!(2 * (self.time - self.selected_at) >= period, "too early");
        }
        let changes_first = on_rise != idle;
        for bit in 0..bits as usize {
            let (word, shift) = (at::BUFFER / 4 + bit / 32, bit % 32 / 8 * 8 + 7 - bit % 8);
            let mosi = self.registers[word] >> shift & 1 != 0;
            let miso;
            if changes_first {
                self.set_clock(!idle, mosi);
                miso = self.miso();
                self.set_clock(idle, mosi);
            } else {
                miso = self.miso();
                self.set_clock(!idle, mosi);
                self.set_clock(idle, mosi);
            }
            self.registers[word] = self.registers[word] & !(1 << shift) | u32::from(miso) << shift;
        }
        self.last_edge = self.time + period * u64::from(bits);
        self.ends = Some(self.last_edge);
    }
}

/// What a master, a pin and a thread each have of the world.
struct Shared(Rc<RefCell<World>>);

impl Hardware for Shared {
    fn now(&self) -> u64 {
        let mut world = self.0.borrow_mut();
        world.asked += 1;
        if world.asked == 2 && world.ends.is_some() {
            let held_up = world.held_up;
            world.advance(held_up);
        }
        world.advance(US / 4);
        world.time / US
    }

    fn read(&self, offset: usize) -> u32 {
        let world = self.0.borrow();
        assert!(
            offset == at::SLAVE || world.ends.is_none(),
            "read too early"
        );
        if offset == at::SLAVE {
            world.looked.set(world.looked.get() + 1);
        }
        world.register(offset)
    }

    fn write(&mut self, offset: usize, value: u32) {
        let mut world = self.0.borrow_mut();
        assert!(world.ends.is_none(), "changed while a transfer runs");
        world.registers[offset / 4] = value;
        if offset == at::COMMAND {
            assert_eq!(value, START);
            world.start();
            world.asked = 0;
        } else if offset == at::PIN && !world.late_idle {
            world.set_clock(value & IDLE_HIGH != 0, false);
        }
    }

    fn restart(&mut self) {
        let mut world = self.0.borrow_mut();
        assert!(world.selected().is_none(), "a device sees the reset");
        world.registers = after_reset();
        world.clock = false;
        world.ends = None;
        world.dead = false;
        world.restarts += 1;
    }
}

struct Select(Rc<RefCell<World>>, usize);

impl ErrorType for Select {
    type Error = Infallible;
}

impl OutputPin for Select {
    fn set_low(&mut self) -> Result<(), Infallible> {
        let mut world = self.0.borrow_mut();
        let clock = world.clock;
        world.selected_at = world.time;
        world.devices[self.1].select(true, clock);
        world.selected();
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        let mut world = self.0.borrow_mut();
        let clock = world.clock;
        if !world.dead {
            assert!(world.ends.is_none(), "in the middle of a transfer");
            let [before, count] = [
                world.register(at::CLOCK) >> 18,
                world.register(at::CLOCK) & 63,
            ];
            let period = u64::from((before + 1) * (count + 1));
            assert!(2 * (world.time - world.last_edge) >= period, "too soon");
        }
        world.devices[self.1].select(false, clock);
        Ok(())
    }
}

struct Thread(Rc<RefCell<World>>);

impl Wait for Thread {
    fn wait(&mut self, until: u64) {
        let mut world = self.0.borrow_mut();
        world.slept += 1;
        if world.asked == 1 {
            let held_up = world.held_up;
            world.advance(held_up);
        }
        if world.false_alarms > 0 {
            world.false_alarms -= 1;
            return;
        }
        assert_eq!(
            world.register(at::SLAVE) & !DONE,
            INTERRUPT,
            "nothing wakes it"
        );
        let end = world.ends.unwrap_or(u64::MAX).min(until * US);
        let left = end.saturating_sub(world.time);
        world.advance(left);
        if world.register(at::SLAVE) & DONE != 0 {
            world.registers[at::SLAVE / 4] = silent(world.register(at::SLAVE));
        }
    }

    fn pause(&mut self, us: u32) {
        let mut world = self.0.borrow_mut();
        world.paused.push(us);
        world.advance(u64::from(us) * US);
    }
}

/// A thread with a device for each of these modes, all on one bus.
struct Bench {
    world: Rc<RefCell<World>>,
    master: Master<Shared>,
}

impl Bench {
    fn new(modes: &[u8]) -> Self {
        let world = World::new(modes);
        let master = Master::new(Shared(world.clone()));
        Self { world, master }
    }

    fn run(
        &mut self,
        device: usize,
        frequency_hz: u32,
        operations: &mut [Operation<'_, u8>],
    ) -> Result<(), Error> {
        let mode = self.world.borrow().devices[device].mode;
        let result = self.master.transaction(
            Settings::new(frequency_hz, mode).unwrap(),
            operations,
            &mut Select(self.world.clone(), device),
            &mut Thread(self.world.clone()),
        );
        assert!(self.world.borrow().selected().is_none());
        result
    }

    fn heard(&self, device: usize) -> Vec<u8> {
        let mut world = self.world.borrow_mut();
        let heard = core::mem::take(&mut world.devices[device].heard);
        assert_eq!(heard.len(), 1, "selected once for each transaction");
        heard.concat()
    }
}

fn pattern(count: usize, seed: u8) -> Vec<u8> {
    let bytes = (0..count).map(|n| (n as u8).wrapping_mul(37).wrapping_add(seed));
    bytes.collect()
}

#[test]
fn registers_as_worked_out_by_hand_from_the_manual() {
    // f = 80 MHz / ((N + 1) (PRE + 1)), H = (N + 1) / 2 - 1, L = N. PRE from bit 18, N from 12, H from 6.
    for (frequency_hz, pre, n, h) in [
        (10_000_000, 0, 7, 3),
        (8_000_000, 0, 9, 4),
        (1_000_000, 1, 39, 19),
        (100_000, 15, 49, 24),
        // 80 / 7 = 11.4 MHz would be too fast, and 8.9 MHz is odd: 4 of 9 cycles are high.
        (9_000_000, 0, 8, 3),
    ] {
        let settings = Settings::new(frequency_hz, 0).unwrap();
        assert_eq!(settings.clock, pre << 18 | n << 12 | h << 6 | n);
        assert_eq!(settings.cycles, (pre + 1) * (n + 1));
    }
    // Table 20.4-1: idle level, edge, delay of the input.
    for (mode, idle, edge, delay) in [(0, 0, 0, 2), (1, 0, 1, 1), (2, 1, 1, 1), (3, 1, 0, 2)] {
        let mut bench = Bench::new(&[mode]);
        bench.run(0, 1_000_000, &mut [Write(&[1])]).unwrap();
        let world = bench.world.borrow();
        assert_eq!(world.register(at::PIN), idle << 29 | 7);
        assert_eq!(world.register(at::USER), 0x1800_0001 | edge << 7);
        assert_eq!(world.register(at::DELAYS), delay << 16);
        assert_eq!(world.register(at::CLOCK), 1 << 18 | 39 << 12 | 19 << 6 | 39);
    }
}

#[test]
fn signals_and_addresses_of_both_buses() {
    let two = Bus::Two.signals();
    assert_eq!((two.clock, two.miso, two.mosi), (8, 9, 10));
    let three = Bus::Three.signals();
    assert_eq!((three.clock, three.miso, three.mosi), (63, 64, 65));
    assert_eq!(Bus::Two.base() + at::SLAVE, 0x3FF6_4038);
    assert_eq!(Bus::Three.base() + at::BUFFER, 0x3FF6_5080);
}

#[test]
fn every_frequency_is_close_and_never_too_fast() {
    for frequency_hz in FREQUENCIES_HZ.step_by(997).chain([10_000_000]) {
        let settings = Settings::new(frequency_hz, 0).unwrap();
        let cycles = settings.cycles;
        let wanted = 80_000_000u32.div_ceil(frequency_hz);
        // At most 3 % slower than the next whole number of cycles.
        assert!(cycles >= wanted && (cycles - wanted) * 100 <= wanted * 3);
        let [before, count] = [settings.clock >> 18, settings.clock >> 12 & 63].map(|n| n + 1);
        assert_eq!(before * count, cycles);
        // Each half lasts at least two fifths of the clock.
        let high = (count / 2) * before;
        assert!(high * 5 >= cycles * 2, "{frequency_hz}: {high} of {cycles}");
    }
}

#[test]
fn refuses_other_frequencies_and_modes() {
    for frequency_hz in [0, 99_999, 10_000_001, u32::MAX] {
        assert_eq!(Settings::new(frequency_hz, 0), None);
    }
    for mode in [4, 255] {
        assert_eq!(Settings::new(1_000_000, mode), None);
    }
    assert!(Settings::new(100_000, 3).is_some());
}

#[test]
fn every_length_in_every_mode() {
    for mode in 0..4 {
        for frequency_hz in [100_000, 3_000_000, 10_000_000] {
            for count in [0, 1, 2, 3, 4, 5, 63, 64, 65, 127, 128, 129, 1000] {
                let mut bench = Bench::new(&[mode]);
                let (sent, answer) = (pattern(count, 1), pattern(count, 99));
                bench.world.borrow_mut().devices[0].says = answer.clone();
                let mut got = vec![0; count];
                let result = bench.run(0, frequency_hz, &mut [Transfer(&mut got, &sent)]);
                assert_eq!(result, Ok(()));
                assert_eq!(bench.heard(0), sent, "mode {mode}, {count} bytes");
                assert_eq!(got, answer, "mode {mode}, {count} bytes");

                let mut both = sent.clone();
                let result = bench.run(0, frequency_hz, &mut [TransferInPlace(&mut both)]);
                assert_eq!(result, Ok(()));
                assert_eq!((bench.heard(0), both), (sent, answer));
            }
        }
    }
}

#[test]
fn directions_and_lengths_can_differ() {
    let mut bench = Bench::new(&[0]);
    bench.world.borrow_mut().devices[0].says = pattern(400, 7);
    let (mut read, mut short, mut long) = ([0; 70], [0; 3], [0; 100]);
    let mut operations = [
        Write(&[0x9F]),
        Read(&mut read),
        Transfer(&mut short, &[1, 2, 3, 4, 5]),
        Transfer(&mut long, &[6, 7]),
        Write(&[]),
        Read(&mut []),
        Write(&[8]),
    ];
    assert_eq!(bench.run(0, 1_000_000, &mut operations), Ok(()));
    let mut expected = vec![0x9F];
    expected.extend([0xFF; 70]);
    expected.extend([1, 2, 3, 4, 5, 6, 7]);
    expected.extend([0xFF; 98]);
    expected.push(8);
    assert_eq!(bench.heard(0), expected);
    let says = pattern(400, 7);
    assert_eq!(read, says[1..71]);
    assert_eq!(short, says[71..74]);
    assert_eq!(long, says[76..176]);
}

#[test]
fn a_missing_device_reads_as_ones() {
    let mut bench = Bench::new(&[0]);
    bench.world.borrow_mut().devices[0].says = vec![0xFF; 5];
    let mut got = [0; 5];
    assert_eq!(bench.run(0, 1_000_000, &mut [Read(&mut got)]), Ok(()));
    assert_eq!(got, [0xFF; 5]);
}

/// Each change of the mode and speed, also with a controller that changes its idle level late. The
/// devices check the level of the clock when they are selected.
#[test]
fn devices_with_other_settings_share_a_bus() {
    for late_idle in [false, true] {
        let mut bench = Bench::new(&[0, 1, 2, 3]);
        bench.world.borrow_mut().late_idle = late_idle;
        for from in 0..4 {
            for to in 0..4 {
                for (device, frequency_hz) in [(from, 100_000), (to, 10_000_000), (to, 400_000)] {
                    let sent = pattern(9, device as u8);
                    let result = bench.run(device, frequency_hz, &mut [Write(&sent)]);
                    assert_eq!(result, Ok(()));
                    assert_eq!(bench.heard(device), sent, "{from} to {to}");
                }
            }
        }
    }
}

#[test]
fn settings_are_written_only_for_another_device() {
    let mut bench = Bench::new(&[0, 3]);
    let mut transfers = |device| {
        bench.run(device, 1_000_000, &mut [Write(&[1])]).unwrap();
        core::mem::take(&mut bench.world.borrow_mut().transfers).len()
    };
    // The one that turns the clock around has a byte more, which nobody hears.
    assert_eq!([0, 0, 1, 1, 0].map(&mut transfers), [1, 1, 2, 1, 2]);
}

#[test]
fn only_long_pieces_let_others_run() {
    // 25 bytes take 20 us at 10 MHz, and 26 take 20.8 us.
    for (count, slept) in [
        (1, 0),
        (25, 0),
        (26, 1),
        (64, 1),
        (65, 1),
        (128, 2),
        (154, 3),
    ] {
        let mut bench = Bench::new(&[0]);
        let sent = pattern(count, 3);
        bench.run(0, 10_000_000, &mut [Write(&sent)]).unwrap();
        assert_eq!(bench.world.borrow().slept, slept, "{count} bytes");
    }
    assert_eq!(SPIN_US, 20);
}

/// A thread that sleeps for a piece looks at the controller once, after it. Each other look takes the
/// processor from others for nothing.
#[test]
fn a_long_piece_is_looked_at_once() {
    let mut bench = Bench::new(&[0]);
    let mut got = [0; 1000];
    bench.run(0, 100_000, &mut [Read(&mut got)]).unwrap();
    let world = bench.world.borrow();
    assert_eq!((world.slept, world.looked.get()), (16, 16));
}

#[test]
fn a_signal_without_a_reason_changes_nothing() {
    let mut bench = Bench::new(&[1]);
    bench.world.borrow_mut().false_alarms = 3;
    let sent = pattern(64, 5);
    assert_eq!(bench.run(0, 100_000, &mut [Write(&sent)]), Ok(()));
    assert_eq!(bench.world.borrow().slept, 4);
    assert_eq!(bench.heard(0), sent);
}

/// Other threads may have the processor for a second. The transfer has ended long before.
#[test]
fn a_thread_that_is_late_is_no_error() {
    for count in [1, 64] {
        let mut bench = Bench::new(&[0]);
        bench.world.borrow_mut().held_up = 1_000_000 * US;
        let sent = pattern(count, 5);
        assert_eq!(bench.run(0, 10_000_000, &mut [Write(&sent)]), Ok(()));
        assert_eq!(bench.heard(0), sent);
    }
}

#[test]
fn a_controller_that_hangs_is_reset() {
    // In the first piece, which is spun for or slept for, and in a later one.
    for (dies_after, count, frequency_hz) in
        [(0, 1, 10_000_000), (0, 64, 100_000), (2, 1000, 100_000)]
    {
        let mut bench = Bench::new(&[0]);
        bench.world.borrow_mut().dies_after = Some(dies_after);
        let from = bench.world.borrow().time;
        let sent = pattern(count, 5);
        let result = bench.run(0, frequency_hz, &mut [Write(&sent), Write(&sent)]);
        assert_eq!(result, Err(Error::Stuck));
        // The pieces before, twice the time of the one that hangs, and the time to spare.
        let us = (bench.world.borrow().time - from) / US;
        // A microsecond is the least that it counts with.
        let piece = (8_000_000 / u64::from(frequency_hz) * count.min(BUFFER) as u64).max(1);
        let limit = (u64::from(dies_after) + 2) * piece + u64::from(SPARE_US);
        assert!((limit..limit + 50).contains(&us), "{us} us, not {limit}");
        assert_eq!(bench.world.borrow().restarts, 1);

        bench.world.borrow_mut().dies_after = None;
        bench.world.borrow_mut().devices[0].heard.clear();
        assert_eq!(bench.run(0, 100_000, &mut [Write(&sent)]), Ok(()));
        assert_eq!(bench.heard(0), sent);
    }
    assert_eq!(Error::Stuck.kind(), ErrorKind::Other);
}

#[test]
fn a_controller_that_hangs_early_selects_nobody() {
    // The byte that nobody hears turns the clock around for mode 3.
    let mut bench = Bench::new(&[3]);
    bench.world.borrow_mut().dies_after = Some(0);
    let result = bench.run(0, 1_000_000, &mut [Write(&[1])]);
    assert_eq!(result, Err(Error::Stuck));
    assert!(bench.world.borrow().devices[0].heard.is_empty());
    assert_eq!(bench.world.borrow().restarts, 1);
    bench.world.borrow_mut().dies_after = None;
    assert_eq!(bench.run(0, 1_000_000, &mut [Write(&[1])]), Ok(()));
    assert_eq!(bench.heard(0), [1]);
}

#[test]
fn pauses_are_never_shorter() {
    for (ns, paused) in [
        (0, None),
        (1, None),
        (20_000, None),
        (20_001, Some(21)),
        (5_000_000, Some(5000)),
    ] {
        let mut bench = Bench::new(&[0]);
        let from = bench.world.borrow().time;
        bench.run(0, 1_000_000, &mut [DelayNs(ns)]).unwrap();
        let world = bench.world.borrow();
        assert_eq!(world.paused, paused.into_iter().collect::<Vec<_>>());
        assert!((world.time - from) * 1000 >= u64::from(ns) * US);
        assert!(world.transfers.is_empty());
    }
}

/// The handler ends its interrupt, and the thread still sees that the transfer has ended.
#[test]
fn the_handler_keeps_the_end() {
    assert_eq!(silent(DONE | INTERRUPT | 0x1F << 23), DONE);
    assert_eq!(silent(INTERRUPT), 0);
}
