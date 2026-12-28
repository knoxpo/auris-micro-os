//! What every 1-Wire bus and every driver of a 1-Wire device share: bytes, the checksum, addresses
//! and the search for them. A chip brings the timing, as a [`Bus`]. Uses no heap.
//!
//! Source: the datasheet of the DS18B20 from Analog Devices (formerly Maxim), revision 6, for the
//! commands, the order of the bits and the checksum, and their application note 187 for the search.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(any(test, feature = "simulated"))]
pub mod simulated;

#[cfg(test)]
mod tests;

/// The next 8 bytes choose one device. The others are silent until the next reset.
pub const MATCH: u8 = 0x55;
/// Speaks to every device at once. Only one of them may answer.
pub const SKIP: u8 = 0xCC;
/// All devices send their address at once, one bit at a time.
const SEARCH: u8 = 0xF0;

/// Why something on a 1-Wire bus failed. After any of these, the next [`Bus::reset`] starts afresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Nobody answered.
    NoDevice,
    /// The line stays low, so it is connected to ground, or a device is broken. A missing pull-up
    /// resistor looks the same.
    Shorted,
    /// The line did not show what was sent, or an answer broke off. A device may have been connected
    /// or taken away just then, or two talk at once.
    Disturbed,
    /// The checksum does not fit what arrived.
    Checksum,
    /// The hardware of the chip did not finish in time.
    Stuck,
}

/// A 1-Wire bus on which this program is the master.
pub trait Bus {
    /// Starts afresh, and finds out whether any device is there.
    fn reset(&mut self) -> Result<(), Error>;

    /// Sends the lowest `count` bits, 1 to 8 of them, starting with the lowest. Returns what the line
    /// showed: a device can turn a 1 into a 0. So to read, send ones. The bits above `count` are 0.
    fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error>;

    /// Sends these bytes. A device that talks at the same time is [`Error::Disturbed`].
    fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for &byte in bytes {
            if self.exchange(byte, 8)? != byte {
                return Err(Error::Disturbed);
            }
        }
        Ok(())
    }

    /// Fills `bytes` with what the chosen device sends. Without one, all of them are `0xFF`.
    fn read(&mut self, bytes: &mut [u8]) -> Result<(), Error> {
        for byte in bytes {
            *byte = self.exchange(0xFF, 8)?;
        }
        Ok(())
    }

    /// Resets, and speaks to the device with this address from then on, or to all of them.
    fn select(&mut self, address: Option<&Address>) -> Result<(), Error> {
        self.reset()?;
        match address {
            Some(address) => {
                self.write(&[MATCH])?;
                self.write(&address.0)
            }
            None => self.write(&[SKIP]),
        }
    }
}

/// So that a driver can borrow a bus.
impl<B: Bus> Bus for &mut B {
    fn reset(&mut self) -> Result<(), Error> {
        (**self).reset()
    }
    fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error> {
        (**self).exchange(bits, count)
    }
}

/// The checksum of 1-Wire: 8 bits, x^8 + x^5 + x^4 + 1, lowest bit first. With the checksum itself at
/// the end of `bytes`, the result is 0.
pub const fn checksum(bytes: &[u8]) -> u8 {
    let mut sum = 0;
    let mut n = 0;
    while n < bytes.len() {
        sum ^= bytes[n];
        let mut bit = 0;
        while bit < 8 {
            sum = sum >> 1 ^ if sum & 1 != 0 { 0x8C } else { 0 };
            bit += 1;
        }
        n += 1;
    }
    sum
}

/// What the maker has burned into each device. No two have the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Address([u8; 8]);

impl Address {
    /// As it is on the bus: the family first, and the checksum last. Fails with
    /// [`Error::Checksum`] if that does not fit, and also for eight zeros, which a shorted line
    /// gives.
    pub const fn new(bytes: [u8; 8]) -> Result<Self, Error> {
        if checksum(&bytes) != 0 || bytes[0] == 0 {
            return Err(Error::Checksum);
        }
        Ok(Self(bytes))
    }

    /// The eight bytes, as they are on the bus.
    pub const fn bytes(&self) -> [u8; 8] {
        self.0
    }

    /// What kind of device it is, such as `0x28` for a DS18B20.
    pub const fn family(&self) -> u8 {
        self.0[0]
    }
}

/// Finds the addresses of all devices, one with each [`next`](Self::next). In between, the bus can be
/// used for something else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search {
    last: [u8; 8],
    /// The last place, from 1, where devices differed and the search went to those with a 0. 0 before
    /// the first device, and after the last.
    fork: u8,
    started: bool,
}

impl Search {
    /// A search that begins with the first device. It does nothing on the bus yet.
    pub const fn new() -> Self {
        Self {
            last: [0; 8],
            fork: 0,
            started: false,
        }
    }

    /// The next address, or `None` after the last one. After an error, the same call can be made
    /// again. If it fails several times, start a new search: a disturbance can have shown a device
    /// that is not there. A device that comes or goes meanwhile can be missed.
    #[allow(clippy::should_implement_trait, reason = "it needs the bus each time")]
    pub fn next(&mut self, bus: &mut impl Bus) -> Result<Option<Address>, Error> {
        if self.started && self.fork == 0 {
            return Ok(None);
        }
        bus.reset()?;
        bus.write(&[SEARCH])?;
        let mut bytes = [0; 8];
        let mut fork = 0;
        // Each device sends a bit of its address and then the opposite. If they differ, both are 0.
        // Then the master says which of them go on.
        let mut pair = bus.exchange(0b11, 2)?;
        for place in 1..=64u8 {
            let (byte, bit) = (usize::from(place - 1) / 8, 1 << ((place - 1) % 8));
            let one = match pair {
                0b01 => true,
                0b10 => false,
                0b00 if place == self.fork => true,
                0b00 => {
                    // As the last time up to the fork, and with the zeros first behind it.
                    let one = place < self.fork && self.last[byte] & bit != 0;
                    if !one {
                        fork = place;
                    }
                    one
                }
                // Nobody is left.
                _ => return Err(Error::Disturbed),
            };
            if one {
                bytes[byte] |= bit;
            }
            // The answer, and the next pair with it.
            let (send, count) = if place < 64 { (0b110, 3) } else { (0, 1) };
            let send = send | u8::from(one);
            let seen = bus.exchange(send, count)?;
            if seen & 1 != u8::from(one) {
                return Err(Error::Disturbed);
            }
            pair = seen >> 1;
        }
        let address = Address::new(bytes)?;
        *self = Self {
            last: bytes,
            fork,
            started: true,
        };
        Ok(Some(address))
    }
}
