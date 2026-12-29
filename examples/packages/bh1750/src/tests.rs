//! All of this is with a simulated sensor. It knows only what the datasheet says.
use core::cell::RefCell;

use embedded_hal::i2c::{
    ErrorKind::{self, *},
    ErrorType, NoAcknowledgeSource, Operation,
};

use super::{Resolution::*, *};

const NOBODY: ErrorKind = NoAcknowledge(NoAcknowledgeSource::Address);

/// A bus with a sensor, and the time that passes for it.
struct Sensor {
    address: u8,
    /// The light, in counts at 1 lx. The sensor counts twice as many at 0.5 lx.
    light: u32,
    /// What a read gets. 0 after power on.
    data: u16,
    /// The command that runs, and the milliseconds until its next result.
    running: Option<(u8, u32)>,
    commands: [u8; 4],
    transfers: usize,
    waited_ms: u32,
    /// This transfer fails, counted from 1.
    fails: Option<(usize, ErrorKind)>,
}

impl Sensor {
    fn new() -> RefCell<Self> {
        RefCell::new(Self {
            address: 0x23,
            light: 1200,
            data: 0,
            running: None,
            commands: [0xFF; 4],
            transfers: 0,
            waited_ms: 0,
            fails: None,
        })
    }

    fn lose_power(&mut self) {
        (self.data, self.running) = (0, None);
    }

    /// The slowest sensor that the datasheet allows.
    fn time(command: u8) -> u32 {
        match command {
            0x10 | 0x11 | 0x20 | 0x21 => 180,
            0x13 | 0x23 => 24,
            _ => panic!("the sensor does not know the command {command:#x}"),
        }
    }

    fn pass(&mut self, mut ms: u32) {
        self.waited_ms += ms;
        while let Some((command, left)) = self.running {
            if ms < left {
                self.running = Some((command, left - ms));
                return;
            }
            ms -= left;
            let count = match command {
                0x11 | 0x21 => self.light * 2,
                0x13 | 0x23 => self.light / 4 * 4,
                _ => self.light,
            };
            self.data = count.min(65535) as u16;
            self.running = (command & 0x10 != 0).then_some((command, Self::time(command)));
        }
    }
}

/// The bus and the clock are the same thing here, so both borrow it.
#[derive(Clone, Copy)]
struct Shared<'a>(&'a RefCell<Sensor>);

impl ErrorType for Shared<'_> {
    type Error = ErrorKind;
}

impl I2c for Shared<'_> {
    fn transaction(&mut self, address: u8, all: &mut [Operation]) -> Result<(), ErrorKind> {
        let mut sensor = self.0.borrow_mut();
        sensor.transfers += 1;
        if let Some((number, error)) = sensor.fails
            && number == sensor.transfers
        {
            return Err(error);
        }
        if address != sensor.address {
            return Err(NOBODY);
        }
        match all {
            // It takes one command at a time.
            [Operation::Write([command])] => {
                sensor.commands.rotate_left(1);
                sensor.commands[3] = *command;
                sensor.running = (*command != 0).then(|| (*command, Sensor::time(*command)));
            }
            [Operation::Read(to)] => to.copy_from_slice(&sensor.data.to_be_bytes()),
            _ => panic!("the sensor does not know this transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Shared<'_> {
    fn delay_ns(&mut self, ns: u32) {
        assert_eq!(ns % 1_000_000, 0);
        self.0.borrow_mut().pass(ns / 1_000_000);
    }
}

fn driver(sensor: &RefCell<Sensor>) -> (Bh1750<Shared<'_>>, Shared<'_>) {
    (Bh1750::new(Shared(sensor), ADDRESS), Shared(sensor))
}

const fn light<E>(millilux: u32) -> Result<Light, Error<E>> {
    Ok(Light { millilux })
}

#[test]
fn the_examples_of_the_datasheet_come_out_right() {
    // ROHM rounds them to 28067, 227 and 7.5 lx.
    assert_eq!(OneLux.millilux(0b1000_0011_1001_0000), 28_066_666);
    assert_eq!(FourLux.millilux(0b0000_0001_0001_0000), 226_666);
    assert_eq!(HalfLux.millilux(0b0000_0000_0001_0010), 7_500);
}

#[test]
fn every_count_is_converted_exactly_and_rounded_down() {
    for count in 0..=u16::MAX {
        // count / 1.2 * 1000, in whole numbers that cannot overflow.
        let exact = u64::from(count) * 10_000;
        assert_eq!(u64::from(OneLux.millilux(count)), exact / 12);
        assert_eq!(FourLux.millilux(count), OneLux.millilux(count));
        assert_eq!(u64::from(HalfLux.millilux(count)), exact / 24);
    }
}

#[test]
fn measures_once_in_each_resolution_and_then_sleeps() {
    for (resolution, command, ms) in [
        (OneLux, 0x20, 180),
        (HalfLux, 0x21, 180),
        (FourLux, 0x23, 24),
    ] {
        let sensor = Sensor::new();
        let (mut driver, mut delay) = driver(&sensor);
        assert_eq!(driver.measure(resolution, &mut delay), light(1_000_000));
        let found = sensor.borrow();
        assert_eq!(found.commands, [0xFF, 0xFF, 0xFF, command]);
        assert_eq!((found.transfers, found.waited_ms), (2, ms));
        assert_eq!(found.running, None);
    }
}

#[test]
fn each_measurement_is_new() {
    let sensor = Sensor::new();
    let (mut driver, mut delay) = driver(&sensor);
    for lux in [1000, 0, 5, 54_000] {
        sensor.borrow_mut().light = lux * 12 / 10;
        assert_eq!(driver.measure(OneLux, &mut delay), light(lux * 1000));
    }
}

#[test]
fn both_addresses_work_and_others_are_refused_before_the_bus() {
    for address in [ADDRESS, OTHER_ADDRESS] {
        let sensor = Sensor::new();
        sensor.borrow_mut().address = address;
        let mut driver = Bh1750::new(Shared(&sensor), address);
        let found = driver.measure(OneLux, &mut Shared(&sensor));
        assert_eq!(found, light(1_000_000));
    }
    assert_eq!((ADDRESS, OTHER_ADDRESS), (0b010_0011, 0b101_1100));
    for address in (0..=u8::MAX).filter(|a| ![0x23, 0x5C].contains(a)) {
        let sensor = Sensor::new();
        let mut delay = Shared(&sensor);
        let mut driver = Bh1750::new(Shared(&sensor), address);
        let wrong = Error::WrongAddress(address);
        assert_eq!(driver.measure(OneLux, &mut delay), Err(wrong));
        assert_eq!(driver.start(OneLux, &mut delay), Err(wrong));
        assert_eq!(driver.read(), Err(Error::NotStarted));
        assert_eq!(driver.sleep(), Err(wrong));
        assert_eq!(
            (sensor.borrow().transfers, sensor.borrow().waited_ms),
            (0, 0)
        );
    }
}

#[test]
fn measures_continuously_until_it_sleeps() {
    for (resolution, command) in [(OneLux, 0x10), (HalfLux, 0x11), (FourLux, 0x13)] {
        let sensor = Sensor::new();
        let (mut driver, mut delay) = driver(&sensor);
        assert_eq!(driver.start(resolution, &mut delay), Ok(()));
        assert_eq!(driver.read(), light(1_000_000));
        sensor.borrow_mut().light = 120;
        // Too early, so it is still the old one.
        delay.delay_ms(resolution.wait_ms() - 1);
        assert_eq!(driver.read(), light(1_000_000));
        delay.delay_ms(1);
        assert_eq!(driver.read(), light(100_000));
        assert_eq!(sensor.borrow().commands, [0xFF, 0xFF, 0xFF, command]);
        assert_eq!(driver.sleep(), Ok(()));
        assert_eq!(sensor.borrow().commands, [0xFF, 0xFF, command, 0]);
        assert_eq!(sensor.borrow().running, None);
        assert_eq!(driver.read(), Err(Error::NotStarted));
        assert_eq!(driver.measure(resolution, &mut delay), light(100_000));
    }
}

#[test]
fn a_single_measurement_ends_a_continuous_one() {
    let sensor = Sensor::new();
    let (mut driver, mut delay) = driver(&sensor);
    driver.start(FourLux, &mut delay).unwrap();
    assert_eq!(driver.measure(HalfLux, &mut delay), light(1_000_000));
    // Its count would be converted with the wrong resolution.
    assert_eq!(driver.read(), Err(Error::NotStarted));
}

#[test]
fn reading_without_a_start_does_not_use_the_bus() {
    let sensor = Sensor::new();
    let (mut driver, _) = driver(&sensor);
    assert_eq!(driver.read(), Err(Error::NotStarted));
    assert_eq!(sensor.borrow().transfers, 0);
}

#[test]
fn the_end_of_the_range_is_an_error_and_never_a_number() {
    for (resolution, last, millilux) in [
        (OneLux, 65534, 54_611_666),
        (HalfLux, 32767, 27_305_833),
        (FourLux, 65532, 54_610_000),
    ] {
        let sensor = Sensor::new();
        let (mut driver, mut delay) = driver(&sensor);
        sensor.borrow_mut().light = last;
        assert_eq!(driver.measure(resolution, &mut delay), light(millilux));
        sensor.borrow_mut().light = 100_000;
        let found = driver.measure(resolution, &mut delay);
        assert_eq!(found, Err(Error::TooBright));
        // It goes on, and is right again when it gets darker.
        driver.start(resolution, &mut delay).unwrap();
        assert_eq!(driver.read(), Err(Error::TooBright));
        sensor.borrow_mut().light = 0;
        delay.delay_ms(resolution.wait_ms());
        assert_eq!(driver.read(), light(0));
    }
}

#[test]
fn each_failed_transfer_is_reported_and_the_next_call_works() {
    for error in [NOBODY, Bus, ArbitrationLoss, Overrun, Other] {
        for (number, waited_ms) in [(1, 0), (2, 180)] {
            let sensor = Sensor::new();
            sensor.borrow_mut().fails = Some((number, error));
            let (mut driver, mut delay) = driver(&sensor);
            let found = driver.measure(OneLux, &mut delay);
            assert_eq!(found, Err(Error::Bus(error)));
            // It does not wait for a sensor that has not got the command.
            assert_eq!(sensor.borrow().waited_ms, waited_ms);
            assert_eq!(sensor.borrow().transfers, number);
            assert_eq!(driver.measure(OneLux, &mut delay), light(1_000_000));
        }
    }
}

#[test]
fn after_an_error_a_continuous_measurement_has_to_start_again() {
    let sensor = Sensor::new();
    let (mut driver, mut delay) = driver(&sensor);
    // The start fails.
    sensor.borrow_mut().fails = Some((1, Bus));
    assert_eq!(driver.start(OneLux, &mut delay), Err(Error::Bus(Bus)));
    assert_eq!(sensor.borrow().waited_ms, 0);
    assert_eq!(driver.read(), Err(Error::NotStarted));
    // A read fails because somebody unplugs the sensor. Plugged in again, it would say 0.
    driver.start(OneLux, &mut delay).unwrap();
    let next = sensor.borrow().transfers + 1;
    sensor.borrow_mut().fails = Some((next, NOBODY));
    assert_eq!(driver.read(), Err(Error::Bus(NOBODY)));
    sensor.borrow_mut().lose_power();
    assert_eq!(driver.read(), Err(Error::NotStarted));
    driver.start(OneLux, &mut delay).unwrap();
    assert_eq!(driver.read(), light(1_000_000));
    // Going to sleep fails.
    let next = sensor.borrow().transfers + 1;
    sensor.borrow_mut().fails = Some((next, Bus));
    assert_eq!(driver.sleep(), Err(Error::Bus(Bus)));
    assert_eq!(driver.read(), Err(Error::NotStarted));
    assert_eq!(driver.sleep(), Ok(()));
}

#[test]
fn a_short_loss_of_power_looks_like_the_dark_as_the_text_says() {
    let sensor = Sensor::new();
    let (mut driver, mut delay) = driver(&sensor);
    driver.start(OneLux, &mut delay).unwrap();
    sensor.borrow_mut().lose_power();
    assert_eq!(driver.read(), light(0));
    assert_eq!(driver.measure(OneLux, &mut delay), light(1_000_000));
}
