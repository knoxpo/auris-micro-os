//! All of this is with a simulated sensor. It knows only what the datasheet says.
extern crate std;

use core::cell::RefCell;
use std::{rc::Rc, vec, vec::Vec};

use auris_device::{check, wait};
use embedded_hal_async::i2c::{
    ErrorKind::{self, *},
    ErrorType, NoAcknowledgeSource, Operation,
};

use super::{Resolution::*, *};

const NOBODY: ErrorKind = NoAcknowledge(NoAcknowledgeSource::Address);

/// A sensor, the light on it, and the time that passes for it.
struct Sensor {
    address: u8,
    /// In thousandths of a lux.
    light: u32,
    /// What a read gets. 0 after power on.
    data: u16,
    /// The measurement time, 69 after power on. It stays while the sensor has power.
    time: u8,
    /// The command that runs, and the microseconds until its next result.
    running: Option<(u8, u64)>,
    now_us: u64,
    commands: Vec<u8>,
    transfers: usize,
    /// This transfer fails, counted from 1.
    fails: Option<(usize, ErrorKind)>,
    /// Every transfer fails.
    broken: bool,
}

impl Sensor {
    fn lose_power(&mut self) {
        (self.data, self.running, self.time) = (0, None, 69);
    }

    /// The slowest sensor that the datasheet allows.
    fn time_us(command: u8) -> u64 {
        match command {
            0x10 | 0x11 | 0x20 | 0x21 => 180_000,
            0x13 | 0x23 => 24_000,
            _ => panic!("the sensor does not know the command {command:#x}"),
        }
    }

    /// 1.2 counts for each lux, and twice as many at 0.5 lx.
    fn count(&self, command: u8) -> u16 {
        let each = if command & 0x0F == 1 { 24 } else { 12 };
        let count = u64::from(self.light) * each / 10_000;
        let count = if command & 0x0F == 3 {
            count / 4 * 4
        } else {
            count
        };
        // A longer time counts more.
        (count * u64::from(self.time) / 69).min(65535) as u16
    }

    fn pass(&mut self, mut us: u64) {
        self.now_us += us;
        while let Some((command, left)) = self.running {
            if us < left {
                self.running = Some((command, left - us));
                return;
            }
            us -= left;
            self.data = self.count(command);
            let next = Self::time_us(command) * u64::from(self.time) / 69;
            self.running = (command & 0x10 != 0).then_some((command, next));
        }
    }
}

/// The bus and the clock of the driver are the same thing here.
#[derive(Clone)]
struct Part(Rc<RefCell<Sensor>>);

impl ErrorType for Part {
    type Error = ErrorKind;
}

impl I2c for Part {
    async fn transaction(
        &mut self,
        address: u8,
        all: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        let mut sensor = self.0.borrow_mut();
        sensor.transfers += 1;
        if let Some((number, error)) = sensor.fails
            && number == sensor.transfers
        {
            return Err(error);
        }
        if sensor.broken || address != sensor.address {
            return Err(NOBODY);
        }
        match all {
            // It takes one command at a time.
            [Operation::Write([command])] => match *command {
                0x40..=0x47 => sensor.time = (sensor.time & 0x1F) | (command << 5),
                0x60..=0x7F => sensor.time = (sensor.time & 0xE0) | (command & 0x1F),
                command => {
                    sensor.commands.push(command);
                    let time = u64::from(sensor.time);
                    sensor.running =
                        (command != 0).then(|| (command, Sensor::time_us(command) * time / 69));
                }
            },
            [Operation::Read(to)] => to.copy_from_slice(&sensor.data.to_be_bytes()),
            _ => panic!("the sensor does not know this transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Part {
    async fn delay_ns(&mut self, ns: u32) {
        assert_eq!(ns % 1000, 0);
        self.0.borrow_mut().pass(u64::from(ns / 1000));
    }
}

impl Clock for Part {
    fn now(&self) -> Time {
        Time(self.0.borrow().now_us)
    }
}

type Driver = Bh1750<Part, Part>;

/// A driver with its own sensor at `address`, in 1,000 lx.
fn at(address: u8, resolution: Resolution) -> (Driver, Part) {
    let part = Part(Rc::new(RefCell::new(Sensor {
        address,
        light: 1_000_000,
        data: 0,
        time: 69,
        running: None,
        now_us: 0,
        commands: vec![],
        transfers: 0,
        fails: None,
        broken: false,
    })));
    let options = Options {
        address,
        resolution,
    };
    let bind = Bind { bus: part.clone() };
    (Bh1750::new(bind, part.clone(), options), part)
}

fn driver(resolution: Resolution) -> (Driver, Part) {
    at(0x23, resolution)
}

/// Millilux and quality.
fn value(found: Result<Reading<Illuminance>, Error>) -> (u32, Quality) {
    let found = found.unwrap();
    (found.value.millilux, found.quality)
}

#[test]
fn it_passes_the_checks_of_its_classes_in_every_resolution() {
    for resolution in [HalfLux, OneLux, FourLux] {
        let new = || driver(resolution).0;
        let broken = |d: &mut Driver, now| d.bus.0.borrow_mut().broken = now;
        let light = |d: &mut Driver, l: Illuminance| d.bus.0.borrow_mut().light = l.millilux;
        check::light_sensor(new, broken, light);
        check::continuous_light(new, broken, light);
    }
}

#[test]
fn the_examples_of_the_datasheet_come_out_right() {
    // ROHM rounds them to 28067, 227 and 7.5 lx.
    assert_eq!(OneLux.light(0b1000_0011_1001_0000).millilux, 28_066_666);
    assert_eq!(FourLux.light(0b0000_0001_0001_0000).millilux, 226_666);
    assert_eq!(HalfLux.light(0b0000_0000_0001_0010).millilux, 7_500);
}

#[test]
fn every_count_is_converted_exactly_and_rounded_down() {
    for count in 0..=u16::MAX {
        // count / 1.2 * 1000, in whole numbers that cannot overflow.
        let exact = u64::from(count) * 10_000;
        assert_eq!(u64::from(OneLux.light(count).millilux), exact / 12);
        assert_eq!(FourLux.light(count), OneLux.light(count));
        assert_eq!(u64::from(HalfLux.light(count).millilux), exact / 24);
    }
}

#[test]
fn measures_once_in_each_resolution_and_waits_the_longest_time() {
    for (resolution, command, us) in [
        (OneLux, 0x20, 180_000),
        (HalfLux, 0x21, 180_000),
        (FourLux, 0x23, 24_000),
    ] {
        let (mut driver, part) = driver(resolution);
        let found = wait(driver.measure_light()).unwrap();
        assert_eq!((found.value.millilux, found.at), (1_000_000, Time(us)));
        assert_eq!(part.0.borrow().commands, [command]);
        // The two of the measurement time, the command and the value.
        assert_eq!(part.0.borrow().transfers, 4);
    }
}

#[test]
fn measures_continuously_until_it_is_stopped() {
    for (resolution, command, us) in [
        (OneLux, 0x10, 180_000),
        (HalfLux, 0x11, 180_000),
        (FourLux, 0x13, 24_000),
    ] {
        let (mut driver, part) = driver(resolution);
        wait(driver.start_light()).unwrap();
        assert_eq!(part.0.borrow().now_us, 0, "start_light does not wait");
        let first = wait(driver.next_light()).unwrap();
        assert_eq!(first.at, Time(us));
        // A program that comes late does not wait again.
        part.0.borrow_mut().pass(10 * us);
        assert_eq!(wait(driver.next_light()).unwrap().at, Time(11 * us));
        assert_eq!(wait(driver.next_light()).unwrap().at, Time(12 * us));
        wait(driver.stop_light()).unwrap();
        assert_eq!(part.0.borrow().commands, [command, 0]);
        assert_eq!(part.0.borrow().running, None);
    }
}

#[test]
fn darkness_and_the_end_of_the_range_are_said() {
    let (mut driver, part) = driver(OneLux);
    for (millilux, found) in [
        (0, (2_500, Quality::AtMost)),
        (2_500, (2_500, Quality::AtMost)),
        // 4 counts.
        (3_334, (3_333, Quality::Good)),
        (54_610_000, (54_610_000, Quality::Good)),
        (54_612_500, (54_612_500, Quality::AtLeast)),
        (100_000_000, (54_612_500, Quality::AtLeast)),
    ] {
        part.0.borrow_mut().light = millilux;
        assert_eq!(value(wait(driver.measure_light())), found, "{millilux}");
    }
}

#[test]
fn both_addresses_work_and_others_are_refused_before_the_bus() {
    for address in [0x23, 0x5C] {
        let (mut driver, _) = at(address, OneLux);
        assert_eq!(value(wait(driver.measure_light())).0, 1_000_000);
    }
    for address in (0..=u8::MAX).filter(|a| ![0x23, 0x5C].contains(a)) {
        let (mut driver, part) = at(address, OneLux);
        let refused = Err(Error::Unsupported);
        assert_eq!(wait(driver.measure_light()), refused);
        assert_eq!(wait(driver.start_light()), Err(Error::Unsupported));
        assert_eq!(wait(driver.next_light()), refused);
        assert_eq!(wait(driver.stop_light()), Err(Error::Unsupported));
        assert_eq!(part.0.borrow().transfers, 0);
    }
}

#[test]
fn each_failed_transfer_is_reported_and_the_next_call_works() {
    for (error, said) in [
        (NOBODY, Error::NoAnswer),
        (Bus, Error::Bus),
        (ArbitrationLoss, Error::Bus),
        (Overrun, Error::Bus),
        (Other, Error::Bus),
    ] {
        for (number, waited_us) in [(1, 0), (2, 0), (3, 0), (4, 180_000)] {
            let (mut driver, part) = driver(OneLux);
            part.0.borrow_mut().fails = Some((number, error));
            assert_eq!(wait(driver.measure_light()), Err(said));
            // It does not wait for a sensor that has not got the command.
            assert_eq!(part.0.borrow().now_us, waited_us);
            assert_eq!(part.0.borrow().transfers, number);
            assert_eq!(value(wait(driver.measure_light())).0, 1_000_000);
        }
    }
}

#[test]
fn after_a_failed_read_the_next_call_sends_the_command_again() {
    let (mut driver, part) = driver(OneLux);
    wait(driver.start_light()).unwrap();
    wait(driver.next_light()).unwrap();
    // Somebody unplugs the sensor and plugs it in again.
    part.0.borrow_mut().fails = Some((5, NOBODY));
    assert_eq!(wait(driver.next_light()), Err(Error::NoAnswer));
    part.0.borrow_mut().lose_power();
    assert_eq!(value(wait(driver.next_light())), (1_000_000, Quality::Good));
    assert_eq!(part.0.borrow().commands, [0x10, 0x10]);
}

#[test]
fn a_short_loss_of_power_looks_like_the_dark_once_and_then_it_measures_again() {
    let (mut driver, part) = driver(OneLux);
    wait(driver.start_light()).unwrap();
    part.0.borrow_mut().lose_power();
    assert_eq!(value(wait(driver.next_light())), (2_500, Quality::AtMost));
    for _ in 0..2 {
        assert_eq!(value(wait(driver.next_light())), (1_000_000, Quality::Good));
    }
    assert_eq!(part.0.borrow().commands, [0x10, 0x10]);
}

#[test]
fn a_measurement_time_that_was_left_in_the_sensor_is_set_back() {
    // The chip started again, and the sensor kept what the program before had set.
    for time in [31, 254] {
        let (mut driver, part) = driver(OneLux);
        part.0.borrow_mut().time = time;
        assert_eq!(value(wait(driver.measure_light())).0, 1_000_000);
        part.0.borrow_mut().time = time;
        wait(driver.start_light()).unwrap();
        assert_eq!(value(wait(driver.next_light())).0, 1_000_000);
        assert_eq!(part.0.borrow().time, 69);
    }
}

#[test]
fn the_limits_fit_the_resolution() {
    for (resolution, finest, most, usual_ms) in [
        (HalfLux, 416, 27_306_250, 180),
        (OneLux, 833, 54_612_500, 180),
        (FourLux, 3_333, 54_612_500, 24),
    ] {
        let limits = driver(resolution).0.light_limits();
        assert_eq!(limits.finest.millilux, finest);
        assert_eq!(limits.most.millilux, most);
        assert_eq!(limits.usual_ms, usual_ms);
    }
}
