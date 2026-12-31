//! Puts a driver from elsewhere behind `sensor.light.v1`, so that a board file can name it. It is the example of
//! the page "Port a Rust driver". The driver from elsewhere is `lumen.rs`, for a part that does not exist.
#![no_std]
#![forbid(unsafe_code)]

// In a real port, this is a crate from crates.io in `[dependencies]`.
pub mod lumen;

use auris_device::{
    Clock, Error, Quality, Reading,
    light_sensor::v1::{Illuminance, LightLimits, LightSensor},
    wait,
};
use embedded_hal_async::{
    delay::DelayNs,
    i2c::{ErrorType, I2c, Operation},
};
use lumen::LumenSensor;

/// The bus of Auris, which is async, for a driver that blocks.
#[derive(Debug)]
struct Blocking<B>(B);

impl<B: ErrorType> ErrorType for Blocking<B> {
    type Error = B::Error;
}

impl<B: I2c> embedded_hal::i2c::I2c for Blocking<B> {
    fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), B::Error> {
        wait(self.0.transaction(address, operations))
    }
}

#[derive(Debug)]
pub struct Bind<B> {
    pub bus: B,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub address: u8,
}

#[derive(Debug)]
pub struct Lumen<B, T> {
    sensor: LumenSensor<Blocking<B>>,
    clock: T,
}

impl<B: I2c, T: DelayNs + Clock> Lumen<B, T> {
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            sensor: LumenSensor::new(Blocking(bind.bus), options.address),
            clock,
        }
    }
}

const FINEST: Illuminance = Illuminance { millilux: 1_000 };
const MOST: Illuminance = Illuminance {
    millilux: 65_534_000,
};

fn error<E: embedded_hal::i2c::Error>(error: lumen::Error<E>) -> Error {
    match error {
        lumen::Error::I2c(error) => Error::i2c(error),
        lumen::Error::Saturated => Error::Unsupported,
    }
}

impl<B: I2c, T: DelayNs + Clock> LightSensor for Lumen<B, T> {
    fn light_limits(&self) -> LightLimits {
        LightLimits::new(FINEST, MOST, LumenSensor::<Blocking<B>>::MEASURE_MS)
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.sensor.start().map_err(error)?;
        self.clock
            .delay_ms(LumenSensor::<Blocking<B>>::MEASURE_MS)
            .await;
        let (light, quality) = match self.sensor.read_lux() {
            Ok(0) => (FINEST, Quality::AtMost),
            Ok(lux) => {
                let millilux = u32::from(lux) * 1000;
                (Illuminance { millilux }, Quality::Good)
            }
            Err(lumen::Error::Saturated) => (MOST, Quality::AtLeast),
            Err(other) => return Err(error(other)),
        };
        Ok(Reading::new(light, self.clock.now(), quality))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use core::cell::RefCell;
    use std::rc::Rc;

    use auris_device::{Time, check};
    use embedded_hal_async::i2c::{ErrorKind, NoAcknowledgeSource};

    use super::*;

    struct Sensor {
        lux: u32,
        now_us: u64,
        broken: bool,
    }

    #[derive(Clone)]
    struct Part(Rc<RefCell<Sensor>>);

    impl ErrorType for Part {
        type Error = ErrorKind;
    }

    impl I2c for Part {
        async fn transaction(
            &mut self,
            _: u8,
            operations: &mut [Operation<'_>],
        ) -> Result<(), ErrorKind> {
            let sensor = self.0.borrow();
            if sensor.broken {
                return Err(ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address));
            }
            if let [_, Operation::Read(answer)] = operations {
                answer.copy_from_slice(&(sensor.lux.min(0xFFFF) as u16).to_be_bytes());
            }
            Ok(())
        }
    }

    impl DelayNs for Part {
        async fn delay_ns(&mut self, ns: u32) {
            self.0.borrow_mut().now_us += u64::from(ns / 1000);
        }
    }

    impl Clock for Part {
        fn now(&self) -> Time {
            Time(self.0.borrow().now_us)
        }
    }

    #[test]
    fn it_passes_the_checks_of_its_class() {
        // The driver from elsewhere keeps the bus for itself, so the test keeps a copy of the part.
        let part = Part(Rc::new(RefCell::new(Sensor {
            lux: 0,
            now_us: 0,
            broken: false,
        })));
        check::light_sensor(
            || {
                let bind = Bind { bus: part.clone() };
                Lumen::new(bind, part.clone(), Options { address: 0x29 })
            },
            |_, broken| part.0.borrow_mut().broken = broken,
            |_, light| part.0.borrow_mut().lux = light.millilux / 1000,
        );
    }
}
