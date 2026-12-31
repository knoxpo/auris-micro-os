//! The light sensor VEML7700 from Vishay on an I2C bus. It provides `sensor.light.v1` and
//! `sensor.light.continuous.v1`. Uses no heap and no buffer.
//!
//! **Only simulated: no real sensor was ever connected.** The tests use a simulated one, written from the
//! same documents as the driver. So a wrong reading of them would be in both.
//!
//! # Where the numbers come from
//! Vishay's datasheet "VEML7700", document 84286, Rev. 1.8 of 28 November 2024, and its application note
//! "Designing the VEML7700 Into an Application", document 84323, of 6 March 2025. They have the address,
//! the registers, the lux for each count, the dark offset, the times and the formula for bright light.
//! No code of others is copied.
//!
//! # What the values mean
//! - With the gains eighth and quarter, every value goes through the maker's formula, because the sensor
//!   is not linear in bright light: 10,000 lx from the plain factor are 14,800 lx. The maker says that it
//!   holds up to around 100,000 lx, so more than that is `AtLeast` 100,000 lx.
//! - With the gains one and two, the maker gives no formula. More than 1,000 lx is `Uncertain`.
//! - Up to 3 counts can also be full darkness, so they are `AtMost` with the value of 3 counts, and
//!   never 0 lx.
//!
//! # What is left out
//! Choosing gain and time by itself, the white channel, the limits with their interrupt bits and the
//! power saving modes.
#![no_std]
#![forbid(unsafe_code)]

use auris_device::{
    Clock, Error, Quality, Reading, Time,
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

const ADDRESS: u8 = 0x10;

// The registers. Each has 16 bits, the lower byte first.
const CONFIG: u8 = 0x00;
const POWER_SAVING: u8 = 0x03;
const LIGHT: u8 = 0x04;
const ID: u8 = 0x07;

/// The lower byte of the register `ID`.
const DEVICE: u8 = 0x81;
/// The bit of `CONFIG` that shuts the sensor down.
const SHUT_DOWN: u16 = 1;
/// The most that the sensor can count in full darkness.
const DARK: u16 = 3;
/// The end of what the maker's formula is good for, in millilux.
const MOST: u32 = 100_000_000;
/// Above this, a value of the gains one and two is `Uncertain`, in millilux.
const LINEAR: u32 = 1_000_000;
/// The time from the wake-up to the start of the first measurement.
const WAKE_US: u32 = 2_500;

/// How much the sensor amplifies. More is finer, and ends earlier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gain {
    /// An eighth. For every light up to full sun.
    Eighth,
    Quarter,
    /// For dim light only.
    One,
    /// For very dim light, such as behind dark glass.
    Two,
}

/// What it is connected to.
#[derive(Debug)]
pub struct Bind<B> {
    pub bus: B,
}

/// What the board file chooses.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The sensor has only `0x10`.
    pub address: u8,
    pub gain: Gain,
    /// How long it collects light for one value: 25, 50, 100, 200, 400 or 800 ms.
    pub exposure_ms: u32,
}

/// `y = 6.0135E-13 x^4 - 9.3924E-9 x^3 + 8.1488E-5 x^2 + 1.0023 x` of the application note, with `x` and
/// `y` in lux, here for millilux in whole numbers. It is good for `x` up to 30,000 lx, where `y` is far
/// above `MOST`. A division at run time would cost much flash, so it only shifts.
const fn corrected(plain: u32) -> u32 {
    // The factors for millilux, in parts of 2^90, 2^70 and 2^50. The compiler computes them.
    const FOURTH: i64 = (6.0135e-13 * 1e-9 * (1u128 << 90) as f64) as i64;
    const THIRD: i64 = (-9.3924e-9 * 1e-6 * (1u128 << 90) as f64) as i64;
    const SECOND: i64 = (8.1488e-5 * 1e-3 * (1u128 << 70) as f64) as i64;
    const REST: i64 = (0.0023 * (1u64 << 50) as f64) as i64;

    let x = if plain > 30_000_000 {
        30_000_000
    } else {
        plain as i64
    };
    let a = THIRD + FOURTH * x;
    let b = SECOND + (a >> 20) * x;
    let c = REST + (b >> 20) * x;
    (x + (((c >> 20) * x) >> 30)) as u32
}

impl Options {
    const fn low_gain(&self) -> bool {
        matches!(self.gain, Gain::Eighth | Gain::Quarter)
    }

    /// What `CONFIG` gets to measure. `None` if the sensor cannot do it.
    const fn config(&self) -> Option<u16> {
        let gain = match self.gain {
            Gain::One => 0b00,
            Gain::Two => 0b01,
            Gain::Eighth => 0b10,
            Gain::Quarter => 0b11,
        };
        let time = match self.exposure_ms {
            25 => 0b1100,
            50 => 0b1000,
            100 => 0b0000,
            200 => 0b0001,
            400 => 0b0010,
            800 => 0b0011,
            _ => return None,
        };
        if self.address != ADDRESS {
            return None;
        }
        Some(gain << 11 | time << 6)
    }

    /// What this many counts are, in millilux.
    const fn millilux(&self, count: u16) -> u32 {
        // One count is 0.0042 lx with gain two and 800 ms, and twice as much for each step down.
        let gain = match self.gain {
            Gain::Two => 1,
            Gain::One => 2,
            Gain::Quarter => 8,
            Gain::Eighth => 16,
        };
        // Only an exposure that the sensor cannot have is outside, and nothing is measured with it.
        let exposure = match self.exposure_ms {
            ms @ 25..=800 => ms,
            _ => 100,
        };
        // In ten-thousandths of a lux, at most 21,504, so the product fits.
        let plain = count as u32 * (42 * gain * (800 / exposure)) / 10;
        if self.low_gain() {
            corrected(plain)
        } else {
            plain
        }
    }

    const fn most(&self) -> u32 {
        let most = self.millilux(u16::MAX);
        if most > MOST { MOST } else { most }
    }

    /// The longest time for one measurement: the maker says that it can take 30 % longer.
    const fn wait_us(&self) -> u32 {
        match self.exposure_ms {
            ms @ 0..=800 => ms * 1300,
            _ => 800 * 1300,
        }
    }

    fn reading(&self, count: u16, at: Time) -> Reading<Illuminance> {
        let (mut millilux, most) = (self.millilux(count), self.most());
        let quality = if count <= DARK {
            millilux = self.millilux(DARK);
            Quality::AtMost
        } else if count == u16::MAX || millilux > most {
            millilux = most;
            Quality::AtLeast
        } else if !self.low_gain() && millilux > LINEAR {
            Quality::Uncertain
        } else {
            Quality::Good
        };
        Reading::new(Illuminance { millilux }, at, quality)
    }
}

#[derive(Clone, Copy, Debug)]
enum State {
    Stopped,
    /// The sensor has to be set up for a continuous measurement again.
    Failed,
    /// It measures continuously, and has a value that nobody had from this time on.
    Due(Time),
}

/// A VEML7700 on the bus `B`, with the clock `T`.
#[derive(Debug)]
pub struct Veml7700<B, T> {
    bus: B,
    clock: T,
    options: Options,
    state: State,
}

impl<B: I2c, T: DelayNs + Clock> Veml7700<B, T> {
    /// Does nothing on the bus yet.
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            bus: bind.bus,
            clock,
            options,
            state: State::Stopped,
        }
    }

    async fn write(&mut self, register: u8, value: u16) -> Result<(), Error> {
        let [low, high] = value.to_le_bytes();
        let sent = self.bus.write(ADDRESS, &[register, low, high]).await;
        sent.map_err(Error::i2c)
    }

    async fn read(&mut self, register: u8) -> Result<u16, Error> {
        let mut answer = [0; 2];
        let read = self.bus.write_read(ADDRESS, &[register], &mut answer).await;
        read.map_err(Error::i2c)?;
        Ok(u16::from_le_bytes(answer))
    }

    /// Another part at the address must get nothing written to it.
    async fn check_id(&mut self) -> Result<(), Error> {
        match self.read(ID).await? as u8 {
            DEVICE => Ok(()),
            _ => Err(Error::WrongDevice),
        }
    }

    /// Looks who answers, sets it up while it is shut down, and wakes it. Returns what `CONFIG` got.
    async fn wake(&mut self) -> Result<u16, Error> {
        let config = self.options.config().ok_or(Error::Unsupported)?;
        self.check_id().await?;
        // A program before a restart may have turned it on, and it makes the values come later.
        self.write(POWER_SAVING, 0).await?;
        self.write(CONFIG, config | SHUT_DOWN).await?;
        self.write(CONFIG, config).await?;
        Ok(config)
    }

    /// The value that is there. A sensor that lost its power has forgotten its settings, and is shut down.
    async fn fetch(&mut self, config: u16) -> Result<Reading<Illuminance>, Error> {
        if self.read(CONFIG).await? != config {
            return Err(Error::Restarted);
        }
        let count = self.read(LIGHT).await?;
        Ok(self.options.reading(count, self.clock.now()))
    }

    /// The end of a measurement that takes this long from now on.
    fn due(&self, us: u32) -> State {
        State::Due(Time(self.clock.now().0 + u64::from(us)))
    }
}

impl<B: I2c, T: DelayNs + Clock> LightSensor for Veml7700<B, T> {
    fn light_limits(&self) -> LightLimits {
        let options = &self.options;
        LightLimits::new(
            Illuminance {
                millilux: options.millilux(1),
            },
            Illuminance {
                millilux: options.most(),
            },
            (options.wait_us() + WAKE_US).div_ceil(1000),
        )
    }

    /// The sensor has no flag for a new value, and keeps the old one until the next is done. So it
    /// always waits for the longest time that one can take.
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.state = State::Stopped;
        let config = self.wake().await?;
        let us = self.options.wait_us() + WAKE_US;
        self.clock.delay_us(us).await;
        let found = self.fetch(config).await?;
        self.write(CONFIG, config | SHUT_DOWN).await?;
        Ok(found)
    }
}

impl<B: I2c, T: DelayNs + Clock> ContinuousLight for Veml7700<B, T> {
    async fn start_light(&mut self) -> Result<(), Error> {
        self.state = State::Failed;
        self.wake().await?;
        self.state = self.due(self.options.wait_us() + WAKE_US);
        Ok(())
    }

    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if let State::Failed = self.state {
            self.start_light().await?;
        }
        let State::Due(due) = self.state else {
            return Err(Error::NotStarted);
        };
        let left = due.0.saturating_sub(self.clock.now().0);
        self.clock.delay_us(left as u32).await;
        // Until it has the value, so that a call that is dropped here sets the sensor up anew.
        self.state = State::Failed;
        let config = self.options.config().ok_or(Error::Unsupported)?;
        let found = self.fetch(config).await?;
        self.state = self.due(self.options.wait_us());
        Ok(found)
    }

    async fn stop_light(&mut self) -> Result<(), Error> {
        self.state = State::Stopped;
        let config = self.options.config().ok_or(Error::Unsupported)?;
        self.check_id().await?;
        self.write(CONFIG, config | SHUT_DOWN).await
    }
}

/// Compiles the example of the README with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(test)]
mod tests;
