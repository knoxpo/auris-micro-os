//! The light sensor BH1750 from ROHM on an I2C bus. It provides `sensor.light.v1` and
//! `sensor.light.continuous.v1`. Uses no heap and no buffer.
//!
//! **Only simulated: no real sensor was ever connected.** The tests use a simulated one, written from the
//! same datasheet as the driver. So a wrong reading of the datasheet would be in both.
//!
//! # Where the numbers come from
//! ROHM's datasheet "BH1750FVI", No. 11046EDT01, 2011.11, Rev. D. It has the two addresses, the
//! commands, the longest times, the dark count and the 1.2 counts for each lux. No code of others is copied.
//!
//! # What the values mean
//! Up to 3 counts can also be full darkness, so they are `AtMost` with the value of 3 counts, and never
//! 0 lx. The end of the range is `AtLeast`.
//!
//! # What is left out
//! - The sensor can measure longer or shorter, to make up for a dark window in front of it. This
//!   driver does not use that. It sets the time to the one after power on before it measures.
//! - The sensor has no number that says what it is, so this driver never says `WrongDevice`.
#![no_std]
#![forbid(unsafe_code)]

use auris_device::{
    Clock, Error, Quality, Reading, Time,
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

const POWER_DOWN: u8 = 0b0000_0000;
// The two commands that set the time of one measurement to 69, the one after power on.
const TIME_HIGH: u8 = 0b0100_0010;
const TIME_LOW: u8 = 0b0110_0101;
/// Added to the bits of a [`Resolution`]. It measures again and again.
const CONTINUOUS: u8 = 0b0001_0000;
/// Added to the bits of a [`Resolution`]. It measures once and then sleeps.
const ONCE: u8 = 0b0010_0000;
/// The most that the sensor can count in full darkness.
const DARK: u16 = 3;

/// The smallest step that the sensor tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// 0.5 lx. For the dark: it ends at about 27,306 lx, half as far as the others.
    HalfLux,
    /// 1 lx. ROHM recommends it.
    OneLux,
    /// 4 lx, and much faster. It does not filter out the flicker of lamps as well as the others.
    FourLux,
}

impl Resolution {
    /// The longest time for one measurement.
    const fn wait_ms(self) -> u32 {
        match self {
            Self::HalfLux | Self::OneLux => 180,
            Self::FourLux => 24,
        }
    }

    const fn bits(self) -> u8 {
        match self {
            Self::OneLux => 0b00,
            Self::HalfLux => 0b01,
            Self::FourLux => 0b11,
        }
    }

    /// 1.2 counts are 1 lx, and with [`Resolution::HalfLux`] 2.4 counts are. Rounds down.
    const fn light(self, count: u16) -> Illuminance {
        let millilux = match self {
            Self::HalfLux => count as u32 * 1250 / 3,
            Self::OneLux | Self::FourLux => count as u32 * 2500 / 3,
        };
        Illuminance { millilux }
    }
}

/// What it is connected to.
#[derive(Debug)]
pub struct Bind<B> {
    pub bus: B,
}

/// What the board file chooses.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// `0x23` if the pin ADDR of the sensor is low, `0x5C` if it is high.
    pub address: u8,
    pub resolution: Resolution,
}

#[derive(Clone, Copy, Debug)]
enum State {
    Stopped,
    /// The sensor has to get the command for a continuous measurement again.
    Failed,
    /// It measures continuously, and has a value that nobody had from this time on.
    Due(Time),
}

/// A BH1750 on the bus `B`, with the clock `T`.
#[derive(Debug)]
pub struct Bh1750<B, T> {
    bus: B,
    clock: T,
    options: Options,
    state: State,
}

impl<B: I2c, T: DelayNs + Clock> Bh1750<B, T> {
    /// Does nothing on the bus yet.
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            bus: bind.bus,
            clock,
            options,
            state: State::Stopped,
        }
    }

    /// Refuses an address that the sensor cannot have, so that no other part gets the command.
    async fn send(&mut self, command: u8) -> Result<(), Error> {
        let address = self.options.address;
        if !matches!(address, 0x23 | 0x5C) {
            return Err(Error::Unsupported);
        }
        let sent = self.bus.write(address, &[command]).await;
        sent.map_err(Error::i2c)
    }

    /// Sends the command for a measurement. A sensor keeps its measurement time while it has power, and a
    /// program before a restart may have changed it. So that is set first.
    async fn begin(&mut self, mode: u8) -> Result<(), Error> {
        self.send(TIME_HIGH).await?;
        self.send(TIME_LOW).await?;
        self.send(mode | self.options.resolution.bits()).await
    }

    async fn fetch(&mut self) -> Result<Reading<Illuminance>, Error> {
        let mut answer = [0; 2];
        let read = self.bus.read(self.options.address, &mut answer).await;
        read.map_err(Error::i2c)?;
        let (count, quality) = match u16::from_be_bytes(answer) {
            u16::MAX => (u16::MAX, Quality::AtLeast),
            count if count <= DARK => (DARK, Quality::AtMost),
            count => (count, Quality::Good),
        };
        let light = self.options.resolution.light(count);
        Ok(Reading::new(light, self.clock.now(), quality))
    }

    /// The end of the measurement that runs from now on.
    fn due(&self) -> State {
        let us = u64::from(self.options.resolution.wait_ms()) * 1000;
        State::Due(Time(self.clock.now().0 + us))
    }
}

impl<B: I2c, T: DelayNs + Clock> LightSensor for Bh1750<B, T> {
    fn light_limits(&self) -> LightLimits {
        let resolution = self.options.resolution;
        let step = match resolution {
            Resolution::FourLux => 4,
            _ => 1,
        };
        LightLimits::new(
            resolution.light(step),
            resolution.light(u16::MAX),
            resolution.wait_ms(),
        )
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        let resolution = self.options.resolution;
        self.state = State::Stopped;
        self.begin(ONCE).await?;
        self.clock.delay_ms(resolution.wait_ms()).await;
        self.fetch().await
    }
}

impl<B: I2c, T: DelayNs + Clock> ContinuousLight for Bh1750<B, T> {
    async fn start_light(&mut self) -> Result<(), Error> {
        self.state = State::Failed;
        self.begin(CONTINUOUS).await?;
        self.state = self.due();
        Ok(())
    }

    /// The sensor has no flag for a new value, so it waits for the longest time that one can take.
    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if let State::Failed = self.state {
            self.start_light().await?;
        }
        let State::Due(due) = self.state else {
            return Err(Error::NotStarted);
        };
        let left = due.0.saturating_sub(self.clock.now().0);
        self.clock.delay_us(left as u32).await;
        // Until it has the value, so that a call that is dropped here starts the sensor anew.
        self.state = State::Failed;
        let found = self.fetch().await?;
        // A sensor that lost its power answers 0 and measures nothing from then on, and it looks like the
        // dark. So after a dark value the next call sends the command again.
        self.state = match found.quality {
            Quality::AtMost => State::Failed,
            _ => self.due(),
        };
        Ok(found)
    }

    async fn stop_light(&mut self) -> Result<(), Error> {
        self.state = State::Stopped;
        self.send(POWER_DOWN).await
    }
}

/// Compiles the example of the README with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(test)]
mod tests;
