//! The light sensor BH1750 from ROHM on an I2C bus. Uses no heap, and 2 bytes for an answer.
//!
//! **No real sensor was ever connected.** The tests use a simulated one, written from the same
//! datasheet as the driver. So a wrong reading of the datasheet would be in both.
//!
//! # Where the numbers come from
//! ROHM's datasheet "BH1750FVI", No. 11046EDT01, 2011.11, Rev. D. It has the two addresses, the
//! commands, the longest times and the 1.2 counts for each lux. No code of others is copied.
//!
//! # Who may call it
//! Any thread, also several at once with a sensor each. The calls wait for the bus, and
//! [`Bh1750::measure`] and [`Bh1750::start`] also for the sensor, so they do not belong into an
//! interrupt handler. All waiting for the sensor goes through the `delay` of the caller. If that
//! puts the thread to sleep, others run meanwhile.
//!
//! # What is left out
//! - The sensor can measure longer or shorter, to make up for a dark window in front of it. This
//!   driver never changes that time, and counts on the one that the sensor has after power on.
//! - The sensor has no number that says what it is. Another device at its address is not noticed.
#![no_std]
#![forbid(unsafe_code)]

use embedded_hal::{delay::DelayNs, i2c::I2c};

/// If the pin ADDR of the sensor is low.
pub const ADDRESS: u8 = 0x23;
/// If the pin ADDR of the sensor is high.
pub const OTHER_ADDRESS: u8 = 0x5C;

const POWER_DOWN: u8 = 0b0000_0000;
/// Added to the bits of a [`Resolution`]. It measures again and again.
const CONTINUOUS: u8 = 0b0001_0000;
/// Added to the bits of a [`Resolution`]. It measures once and then sleeps.
const ONCE: u8 = 0b0010_0000;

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
    /// The longest time for one measurement, in milliseconds. In continuous measurement, there may be
    /// nothing new if [`Bh1750::read`] is called again earlier.
    pub const fn wait_ms(self) -> u32 {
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
    const fn millilux(self, count: u16) -> u32 {
        match self {
            Self::HalfLux => count as u32 * 1250 / 3,
            Self::OneLux | Self::FourLux => count as u32 * 2500 / 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    /// Thousandths of a lux. At 1000 lx, the datasheet allows the sensor to be 20 % off.
    pub millilux: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus failed, or nothing answered at the address.
    Bus(E),
    /// The sensor cannot have this address.
    WrongAddress(u8),
    /// [`Bh1750::read`] without [`Bh1750::start`] before it, or after an error of the bus.
    NotStarted,
    /// The sensor is at the end of its range, so it can be any amount of light from there on.
    TooBright,
}

pub struct Bh1750<B> {
    bus: B,
    address: u8,
    /// What it measures again and again.
    running: Option<Resolution>,
}

impl<B: I2c> Bh1750<B> {
    /// Does nothing on the bus yet. `address` is [`ADDRESS`] or [`OTHER_ADDRESS`].
    pub const fn new(bus: B, address: u8) -> Self {
        Self {
            bus,
            address,
            running: None,
        }
    }

    /// Measures once, and waits [`Resolution::wait_ms`] for it. The sensor sleeps afterwards, also if it
    /// was measuring continuously before. One that lost its power or was plugged in later works at the
    /// next call.
    pub fn measure(
        &mut self,
        resolution: Resolution,
        delay: &mut impl DelayNs,
    ) -> Result<Light, Error<B::Error>> {
        self.send(ONCE | resolution.bits())?;
        delay.delay_ms(resolution.wait_ms());
        self.fetch(resolution)
    }

    /// Lets the sensor measure again and again until [`Bh1750::sleep`] or [`Bh1750::measure`]. Waits
    /// [`Resolution::wait_ms`] for the first result, so that [`Bh1750::read`] has one.
    pub fn start(
        &mut self,
        resolution: Resolution,
        delay: &mut impl DelayNs,
    ) -> Result<(), Error<B::Error>> {
        self.send(CONTINUOUS | resolution.bits())?;
        delay.delay_ms(resolution.wait_ms());
        self.running = Some(resolution);
        Ok(())
    }

    /// The newest result of a continuous measurement. Does not wait for a new one, so it can be the same
    /// as before.
    ///
    /// After an error of the bus, call [`Bh1750::start`] again: the sensor may have lost its power.
    /// **If it lost its power between two calls and no transfer failed, this returns 0**, as in the
    /// dark. The sensor does not tell the two apart. [`Bh1750::measure`] does not have this problem,
    /// unless the power fails while it waits.
    pub fn read(&mut self) -> Result<Light, Error<B::Error>> {
        let resolution = self.running.ok_or(Error::NotStarted)?;
        let found = self.fetch(resolution);
        if let Err(Error::Bus(_)) = found {
            self.running = None;
        }
        found
    }

    /// Ends a continuous measurement. The sensor then needs almost no current. The next
    /// [`Bh1750::measure`] or [`Bh1750::start`] wakes it.
    pub fn sleep(&mut self) -> Result<(), Error<B::Error>> {
        self.send(POWER_DOWN)
    }

    /// Whatever ran before counts as ended, also if this fails.
    fn send(&mut self, command: u8) -> Result<(), Error<B::Error>> {
        self.running = None;
        if !matches!(self.address, ADDRESS | OTHER_ADDRESS) {
            return Err(Error::WrongAddress(self.address));
        }
        self.bus.write(self.address, &[command]).map_err(Error::Bus)
    }

    fn fetch(&mut self, resolution: Resolution) -> Result<Light, Error<B::Error>> {
        let mut answer = [0; 2];
        self.bus
            .read(self.address, &mut answer)
            .map_err(Error::Bus)?;
        match u16::from_be_bytes(answer) {
            u16::MAX => Err(Error::TooBright),
            count => Ok(Light {
                millilux: resolution.millilux(count),
            }),
        }
    }
}

/// Compiles and runs the example of the README with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(test)]
mod tests;
