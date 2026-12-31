//! With a pretended sensor, on your computer.
extern crate std;

use core::cell::RefCell;
use std::rc::Rc;

use auris_device::{Time, check, wait};
use embedded_hal_async::i2c::{ErrorKind, ErrorType, NoAcknowledgeSource, Operation};

use super::*;

// CHANGE: let it answer as the datasheet says. It has the same mistakes as your reading of it.
struct Sensor {
    who_am_i: u8,
    light: Illuminance,
    result: u16,
    /// Microseconds until the running measurement is done.
    left_us: Option<u64>,
    now_us: u64,
    broken: bool,
}

/// The bus and the clock at once, so that time passes for the sensor too.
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
            [Operation::Write([WHO_AM_I]), Operation::Read(answer)] => {
                answer.copy_from_slice(&[sensor.who_am_i]);
            }
            [Operation::Write([RESULT]), Operation::Read(answer)] => {
                answer.copy_from_slice(&sensor.result.to_be_bytes());
            }
            [Operation::Write([MEASURE, exposure])] => {
                let long = *exposure == 1;
                sensor.left_us = Some(if long { 200_000 } else { 20_000 });
            }
            _ => panic!("the sensor does not know this transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Part {
    async fn delay_ns(&mut self, ns: u32) {
        let mut sensor = self.0.borrow_mut();
        let us = u64::from(ns / 1000);
        sensor.now_us += us;
        sensor.left_us = match sensor.left_us {
            Some(left) if us >= left => {
                sensor.result = (sensor.light.millilux / 1000).min(0xFFFF) as u16;
                None
            }
            left => left.map(|left| left - us),
        };
    }
}

impl Clock for Part {
    fn now(&self) -> Time {
        Time(self.0.borrow().now_us)
    }
}

fn driver(exposure: Exposure) -> {type}<Part, Part> {
    let part = Part(Rc::new(RefCell::new(Sensor {
        who_am_i: MY_PART,
        light: Illuminance { millilux: 300_000 },
        result: 0,
        left_us: None,
        now_us: 0,
        broken: false,
    })));
    let options = Options {
        address: 0x44,
        exposure,
    };
    {type}::new(Bind { bus: part.clone() }, part, options)
}

/// The rules that every light sensor has to keep.
#[test]
fn it_passes_the_checks_of_its_kind() {
    for exposure in [Exposure::Short, Exposure::Long] {
        check::light_sensor(
            || driver(exposure),
            |driver, broken| driver.bus.0.borrow_mut().broken = broken,
            |driver, light| driver.bus.0.borrow_mut().light = light,
        );
    }
}

#[test]
fn another_part_at_the_address_is_an_error() {
    let mut driver = driver(Exposure::Short);
    driver.bus.0.borrow_mut().who_am_i = 0;
    assert_eq!(wait(driver.measure_light()), Err(Error::WrongDevice));
}
