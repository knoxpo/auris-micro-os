//! A part on an SPI bus. It needs only `embedded-hal`, so it also works outside Auris.
#![no_std]
#![forbid(unsafe_code)]

use embedded_hal::{
    delay::DelayNs,
    spi::{Operation, SpiDevice},
};

// CHANGE: the registers and numbers from the datasheet. The board file has the clock and the mode.
/// Says which part it is.
const WHO_AM_I: u8 = 0x00;
const MY_PART: u8 = 0xA5;
/// Starts a measurement.
const MEASURE: u8 = 0x01;
/// Two bytes.
const RESULT: u8 = 0x02;
/// Many parts have this bit in front of a register that is read.
const READ: u8 = 0x80;
/// The longest time that a measurement can take, and not the usual one.
const MEASURE_MS: u32 = 20;

// CHANGE: what your part measures, with the unit in the name, such as `millicelsius: i32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub raw: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus failed.
    Bus(E),
    /// Another part answered, or none. SPI cannot tell the two apart.
    WrongDevice,
}

#[derive(Debug)]
pub struct {type}<S> {
    spi: S,
}

impl<S: SpiDevice> {type}<S> {
    /// Does nothing on the bus yet, because the part may not have power.
    pub const fn new(spi: S) -> Self {
        Self { spi }
    }

    /// Measures once, and waits for it.
    // CHANGE: how your part measures.
    pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Reading, Error<S::Error>> {
        // Without this, a part that is not there would give a value too.
        if self.read(WHO_AM_I)? != [MY_PART] {
            return Err(Error::WrongDevice);
        }
        self.spi.write(&[MEASURE, 1]).map_err(Error::Bus)?;
        delay.delay_ms(MEASURE_MS);
        let raw = u16::from_be_bytes(self.read(RESULT)?);
        Ok(Reading { raw })
    }

    /// In one transaction, so that the part stays selected between the two.
    fn read<const N: usize>(&mut self, register: u8) -> Result<[u8; N], Error<S::Error>> {
        let mut answer = [0; N];
        self.spi
            .transaction(&mut [
                Operation::Write(&[READ | register]),
                Operation::Read(&mut answer),
            ])
            .map_err(Error::Bus)?;
        Ok(answer)
    }
}

#[cfg(test)]
mod tests;
