//! A part on an I2C bus. It needs only `embedded-hal`, so it also works outside Auris.
#![no_std]
#![forbid(unsafe_code)]

use embedded_hal::{delay::DelayNs, i2c::I2c};

// CHANGE: the registers and numbers from the datasheet.
/// Says which part it is.
const WHO_AM_I: u8 = 0x00;
const MY_PART: u8 = 0xA5;
/// Starts a measurement.
const MEASURE: u8 = 0x01;
/// Two bytes.
const RESULT: u8 = 0x02;
/// The longest time that a measurement can take, and not the usual one.
const MEASURE_MS: u32 = 20;

// CHANGE: what your part measures, with the unit in the name, such as `millicelsius: i32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub raw: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus failed, or nothing answered at the address.
    Bus(E),
    /// Another part has this address.
    WrongDevice,
}

#[derive(Debug)]
pub struct {type}<B> {
    bus: B,
    address: u8,
}

impl<B: I2c> {type}<B> {
    /// Does nothing on the bus yet, because the part may not have power.
    pub const fn new(bus: B, address: u8) -> Self {
        Self { bus, address }
    }

    /// Measures once, and waits for it.
    // CHANGE: how your part measures.
    pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Reading, Error<B::Error>> {
        // Never write to a stranger.
        if self.read(WHO_AM_I)? != [MY_PART] {
            return Err(Error::WrongDevice);
        }
        self.bus
            .write(self.address, &[MEASURE])
            .map_err(Error::Bus)?;
        delay.delay_ms(MEASURE_MS);
        let raw = u16::from_be_bytes(self.read(RESULT)?);
        Ok(Reading { raw })
    }

    fn read<const N: usize>(&mut self, register: u8) -> Result<[u8; N], Error<B::Error>> {
        let mut answer = [0; N];
        self.bus
            .write_read(self.address, &[register], &mut answer)
            .map_err(Error::Bus)?;
        Ok(answer)
    }
}

#[cfg(test)]
mod tests;
