//! An output that sends bits as long and short pulses on one wire, for a strip of LEDs. `embedded-hal` has
//! no trait for it. It is for drivers: a program uses the class of the device.
use core::ops::RangeInclusive;

use crate::Error;

/// How long the line is high and then low for one bit, in nanoseconds. Every time in a range is right, so
/// the output can choose one that its hardware has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitShape {
    pub high_ns: RangeInclusive<u16>,
    pub low_ns: RangeInclusive<u16>,
}

/// What the part understands, from its datasheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitFormat {
    pub zero: BitShape,
    pub one: BitShape,
    /// The line has to be low for longer than this, in microseconds, before the part shows what it got.
    pub rest_us: u16,
}

/// A whole output for one part. It has no select line, so nothing else can be on it.
pub trait BitOutput {
    /// Sends these bytes, the highest bit first, without a pause between two bits. Then it keeps the line
    /// low until the part has shown them. Between two calls the line is low.
    ///
    /// The bytes have to be in RAM, which a field of the driver is. A format that the hardware does not have
    /// is `Unsupported`, and so are bytes elsewhere. Then nothing was sent. After any other error, the part
    /// may have got only some of them, and wrong bits at the end. The line has rested then too.
    async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error>;
}

impl<T: BitOutput> BitOutput for &mut T {
    async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
        (**self).send_bits(bytes, format).await
    }
}
