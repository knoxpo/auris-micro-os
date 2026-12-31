extern crate std;

use core::cell::RefCell;
use std::rc::Rc;

use auris_device::{Time, check, wait};
use embedded_hal_async::i2c::{ErrorKind, ErrorType, NoAcknowledgeSource, Operation};

use super::*;

/// What the pretended sensor knows. It says only what the datasheet says.
struct Sensor {
    light: Illuminance,
    device_id: u16,
    config: u16,
    result: u16,
    /// Microseconds until the running measurement is done.
    left_us: Option<u64>,
    now_us: u64,
    broken: bool,
}

/// The bus and the clock of the driver are the same thing here, so time passes for the sensor too.
#[derive(Clone)]
struct Part(Rc<RefCell<Sensor>>);

impl ErrorType for Part {
    type Error = ErrorKind;
}

impl I2c for Part {
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        let mut sensor = self.0.borrow_mut();
        if sensor.broken || address != 0x44 {
            return Err(ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address));
        }
        match operations {
            [Operation::Write([register]), Operation::Read(answer)] => {
                let value = match *register {
                    RESULT => sensor.result,
                    CONFIG => sensor.config,
                    DEVICE_ID => sensor.device_id,
                    other => panic!("the sensor has no register {other:#x}"),
                };
                answer.copy_from_slice(&value.to_be_bytes());
            }
            [Operation::Write([CONFIG, high, low])] => {
                sensor.config = u16::from_be_bytes([*high, *low]) & !(READY | OVERFLOW);
                let long = sensor.config & LONG != 0;
                sensor.left_us = Some(if long { 880_000 } else { 110_000 });
            }
            _ => panic!("the sensor does not know this transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Part {
    async fn delay_ns(&mut self, ns: u32) {
        self.0.borrow_mut().pass(u64::from(ns / 1000));
    }
}

impl Clock for Part {
    fn now(&self) -> Time {
        Time(self.0.borrow().now_us)
    }
}

impl Sensor {
    fn pass(&mut self, us: u64) {
        self.now_us += us;
        match self.left_us {
            Some(left) if us >= left => {
                self.left_us = None;
                self.config |= READY;
                let mut steps = self.light.millilux / 10;
                let mut range = 0;
                while steps > 0xFFF && range < 11 {
                    steps /= 2;
                    range += 1;
                }
                if steps > 0xFFF {
                    self.config |= OVERFLOW;
                }
                self.result = range << 12 | steps.min(0xFFF) as u16;
            }
            left => self.left_us = left.map(|left| left - us),
        }
    }
}

type Driver = Opt3001<Part, Part>;

fn driver(exposure: Exposure) -> Driver {
    let part = Part(Rc::new(RefCell::new(Sensor {
        light: Illuminance { millilux: 300_000 },
        device_id: OPT3001,
        config: 0,
        result: 0,
        left_us: None,
        now_us: 0,
        broken: false,
    })));
    let options = Options {
        address: 0x44,
        exposure,
    };
    Opt3001::new(Bind { bus: part.clone() }, part, options)
}

#[test]
fn it_passes_the_checks_of_its_class() {
    for exposure in [Exposure::Short, Exposure::Long] {
        check::light_sensor(
            || driver(exposure),
            |driver, broken| driver.bus.0.borrow_mut().broken = broken,
            |driver, light| driver.bus.0.borrow_mut().light = light,
        );
    }
}

#[test]
fn another_part_at_the_address_is_no_light_sensor() {
    let mut driver = driver(Exposure::Short);
    driver.bus.0.borrow_mut().device_id = 0x1234;
    assert_eq!(wait(driver.measure_light()), Err(Error::WrongDevice));
}

#[test]
fn a_result_is_steps_of_a_range() {
    assert_eq!(light_of(0x0001).millilux, 10);
    assert_eq!(light_of(0x3456).millilux, 88_800);
    assert_eq!(light_of(0xBFFF), MOST);
}
