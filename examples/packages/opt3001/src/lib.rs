//! The light sensor OPT3001 from Texas Instruments on an I2C bus. It provides `sensor.light.v1`. It is the
//! example of the page "Create a driver", which shows this file piece by piece.
//!
//! **Only simulated: no real sensor was ever connected.** The registers and times are from the datasheet of
//! the OPT3001, written down from memory, so compare them before a program relies on them.
#![no_std]
#![forbid(unsafe_code)]

use auris_device::{
    Clock, Error, Quality, Reading,
    light_sensor::v1::{Illuminance, LightLimits, LightSensor},
};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

const RESULT: u8 = 0x00;
const CONFIG: u8 = 0x01;
const DEVICE_ID: u8 = 0x7F;

/// What the register `DEVICE_ID` of every OPT3001 holds.
const OPT3001: u16 = 0x3001;
/// Choose the range by itself, measure once, then sleep.
const MEASURE_ONCE: u16 = 0b1100_0010_0001_0000;
const LONG: u16 = 1 << 11;
/// The light was above the range.
const OVERFLOW: u16 = 1 << 8;
/// The measurement is done.
const READY: u16 = 1 << 7;

/// One step of the finest range, 0.01 lx.
const FINEST: Illuminance = Illuminance { millilux: 10 };
/// 4095 steps of the widest range.
const MOST: Illuminance = Illuminance {
    millilux: 83_865_600,
};

/// What it is connected to.
#[derive(Debug)]
pub struct Bind<B> {
    pub bus: B,
}

/// How long one measurement takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// 100 ms.
    Short,
    /// 800 ms, with less noise.
    Long,
}

/// What the board file chooses.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub address: u8,
    pub exposure: Exposure,
}

/// An OPT3001 on the bus `B`, with the clock `T`.
#[derive(Debug)]
pub struct Opt3001<B, T> {
    bus: B,
    clock: T,
    options: Options,
}

impl<B: I2c, T: DelayNs + Clock> Opt3001<B, T> {
    /// Does nothing on the bus yet.
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            bus: bind.bus,
            clock,
            options,
        }
    }

    async fn read(&mut self, register: u8) -> Result<u16, Error> {
        let mut answer = [0; 2];
        self.bus
            .write_read(self.options.address, &[register], &mut answer)
            .await
            .map_err(Error::i2c)?;
        Ok(u16::from_be_bytes(answer))
    }

    async fn write(&mut self, register: u8, value: u16) -> Result<(), Error> {
        let [high, low] = value.to_be_bytes();
        self.bus
            .write(self.options.address, &[register, high, low])
            .await
            .map_err(Error::i2c)
    }

    /// The longest time that one measurement can take.
    fn wait_ms(&self) -> u32 {
        match self.options.exposure {
            Exposure::Short => 110,
            Exposure::Long => 880,
        }
    }
}

impl<B: I2c, T: DelayNs + Clock> LightSensor for Opt3001<B, T> {
    fn light_limits(&self) -> LightLimits {
        LightLimits::new(FINEST, MOST, self.wait_ms())
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if self.read(DEVICE_ID).await? != OPT3001 {
            return Err(Error::WrongDevice);
        }
        let config = match self.options.exposure {
            Exposure::Short => MEASURE_ONCE,
            Exposure::Long => MEASURE_ONCE | LONG,
        };
        self.write(CONFIG, config).await?;
        self.clock.delay_ms(self.wait_ms()).await;

        let state = self.read(CONFIG).await?;
        if state & READY == 0 {
            return Err(Error::Timeout);
        }
        let (light, quality) = match light_of(self.read(RESULT).await?) {
            _ if state & OVERFLOW != 0 => (MOST, Quality::AtLeast),
            light if light < FINEST => (FINEST, Quality::AtMost),
            light => (light, Quality::Good),
        };
        Ok(Reading::new(light, self.clock.now(), quality))
    }
}

/// The upper 4 bits are the range, and the others count its steps. The finest step is 0.01 lx.
const fn light_of(result: u16) -> Illuminance {
    let (range, steps) = (result >> 12, result as u32 & 0xFFF);
    Illuminance {
        millilux: (steps * 10) << range,
    }
}

#[cfg(test)]
mod tests;
