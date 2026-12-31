//! A light sensor on an I2C bus. It provides `sensor.light.v1`.
#![no_std]
#![forbid(unsafe_code)]

use auris_device::{
    Clock, Error, Quality, Reading,
    light_sensor::v1::{Illuminance, LightLimits, LightSensor},
};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

// CHANGE: the registers and numbers from the datasheet.
/// Says which part it is.
const WHO_AM_I: u8 = 0x00;
const MY_PART: u8 = 0xA5;
/// Starts a measurement. The value is the exposure.
const MEASURE: u8 = 0x01;
/// Two bytes, in whole lux.
const RESULT: u8 = 0x02;

/// The least above darkness that it can tell.
const FINEST: Illuminance = Illuminance { millilux: 1_000 };
/// The end of its range.
const MOST: Illuminance = Illuminance {
    millilux: 65_535_000,
};

/// What it is connected to: one field for each `bind` in Cargo.toml.
#[derive(Debug)]
pub struct Bind<B> {
    pub bus: B,
}

/// The option `exposure` in Cargo.toml, with the same values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    Short,
    Long,
}

/// What the board file chooses: `address`, and one field for each option in Cargo.toml.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub address: u8,
    pub exposure: Exposure,
}

/// The sensor on the bus `B`, with the clock `T`.
#[derive(Debug)]
pub struct {type}<B, T> {
    bus: B,
    clock: T,
    options: Options,
}

impl<B: I2c, T: DelayNs + Clock> {type}<B, T> {
    /// Does nothing on the bus yet, because the part may not have power. It cannot fail.
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            bus: bind.bus,
            clock,
            options,
        }
    }

    async fn read<const N: usize>(&mut self, register: u8) -> Result<[u8; N], Error> {
        let mut answer = [0; N];
        self.bus
            .write_read(self.options.address, &[register], &mut answer)
            .await
            .map_err(Error::i2c)?;
        Ok(answer)
    }

    async fn write(&mut self, register: u8, value: u8) -> Result<(), Error> {
        self.bus
            .write(self.options.address, &[register, value])
            .await
            .map_err(Error::i2c)
    }

    /// The longest time that a measurement can take.
    fn wait_ms(&self) -> u32 {
        // CHANGE: the longest times in the datasheet, and not the usual ones.
        match self.options.exposure {
            Exposure::Short => 20,
            Exposure::Long => 200,
        }
    }
}

impl<B: I2c, T: DelayNs + Clock> LightSensor for {type}<B, T> {
    fn light_limits(&self) -> LightLimits {
        LightLimits::new(FINEST, MOST, self.wait_ms())
    }

    // CHANGE: how your part measures.
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        // Another part can have this address. Never write to a stranger.
        if self.read(WHO_AM_I).await? != [MY_PART] {
            return Err(Error::WrongDevice);
        }
        let exposure = match self.options.exposure {
            Exposure::Short => 0,
            Exposure::Long => 1,
        };
        self.write(MEASURE, exposure).await?;
        self.clock.delay_ms(self.wait_ms()).await;

        // Never invent a value: darkness and the end of the range say so.
        let (light, quality) = match u16::from_be_bytes(self.read(RESULT).await?) {
            0 => (FINEST, Quality::AtMost),
            u16::MAX => (MOST, Quality::AtLeast),
            lux => (light_of(lux), Quality::Good),
        };
        Ok(Reading::new(light, self.clock.now(), quality))
    }
}

/// Thousandths of a lux from what the part says.
const fn light_of(lux: u16) -> Illuminance {
    // CHANGE: the formula of the datasheet.
    Illuminance {
        millilux: lux as u32 * 1000,
    }
}

#[cfg(test)]
mod tests;
