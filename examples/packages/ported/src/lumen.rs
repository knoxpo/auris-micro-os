//! Stands for a driver from crates.io. The part does not exist. It is written like most of them: it takes the
//! blocking `I2c` of `embedded-hal` 1.0, has an error of its own and knows nothing of Auris.
use embedded_hal::i2c::I2c;

const START: u8 = 0x01;
const RESULT: u8 = 0x02;

#[derive(Debug)]
pub enum Error<E> {
    I2c(E),
    Saturated,
}

#[derive(Debug)]
pub struct LumenSensor<I> {
    i2c: I,
    address: u8,
}

impl<I: I2c> LumenSensor<I> {
    pub const MEASURE_MS: u32 = 50;

    pub fn new(i2c: I, address: u8) -> Self {
        Self { i2c, address }
    }

    pub fn start(&mut self) -> Result<(), Error<I::Error>> {
        self.i2c.write(self.address, &[START]).map_err(Error::I2c)
    }

    /// In whole lux.
    pub fn read_lux(&mut self) -> Result<u16, Error<I::Error>> {
        let mut answer = [0; 2];
        self.i2c
            .write_read(self.address, &[RESULT], &mut answer)
            .map_err(Error::I2c)?;
        match u16::from_be_bytes(answer) {
            u16::MAX => Err(Error::Saturated),
            lux => Ok(lux),
        }
    }
}
