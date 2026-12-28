//! The registers of the two controllers, and a bus with its pins.

use core::convert::Infallible;

use embedded_hal::{digital::OutputPin, spi::Operation};

use super::{
    Bus, Error, Settings, Wait,
    transfer::{Hardware, Master, at, silent},
};
use crate::{peripheral::Claim, pin::Pin, reg, timer};

/// Goes with the number of a signal: the pin decides itself whether it drives its line, and not the
/// controller, which may let go of the data between two transfers (section 6.9, `OEN_SEL`).
const ALWAYS_DRIVES: u32 = 1 << 10;

/// Must run in the handler of the interrupt of this bus. The end of the transfer stays visible.
pub fn on_interrupt(bus: Bus) {
    let slave = bus.base() + at::SLAVE;
    // SAFETY: only keeps this controller from interrupting. The next transfer allows it again.
    unsafe { reg::write(slave, silent(reg::read(slave))) };
}

/// This bus gets its input from this pin from now on, until it is set up again. The pin itself stays as
/// it is. For tests without wires: it can be the output of the same bus.
pub fn hear(bus: Bus, pin: Pin) {
    pin.feed(bus.signals().miso);
}

struct Registers {
    bus: Bus,
    claim: Claim,
}

impl Hardware for Registers {
    fn now(&self) -> u64 {
        timer::now()
    }

    fn read(&self, offset: usize) -> u32 {
        // SAFETY: reading changes nothing in this block, and the offsets are those of `at`.
        unsafe { reg::read(self.bus.base() + offset) }
    }

    fn write(&mut self, offset: usize, value: u32) {
        // SAFETY: the claim makes this the only user of the controller, except for the handler, which
        // only ends its own interrupt. The offsets are those of `at`.
        unsafe { reg::write(self.bus.base() + offset, value) };
    }

    fn restart(&mut self) {
        self.claim.restart();
    }
}

/// A bus and its pins. Dropping it turns the controller off, and leaves clock and data low.
pub struct Spi {
    master: Master<Registers>,
    clock: Pin,
    mosi: Option<Pin>,
}

impl Spi {
    /// The input has the pull-up of its pin, if it has one, so that a missing device reads as 0xFF.
    /// Without `miso`, everything reads as that.
    ///
    /// A panic leaves clock and data to the controller, which stops at the end of its piece. It switches
    /// off every chip select, so no device listens to that.
    ///
    /// `None` if somebody has this controller.
    ///
    /// # Panics
    /// If `clock` or `mosi` is only an input.
    pub fn new(bus: Bus, clock: Pin, mosi: Option<Pin>, miso: Option<Pin>) -> Option<Self> {
        let claim = Claim::take(bus.peripheral())?;
        let signals = bus.signals();
        match miso {
            Some(pin) => pin.input_to(signals.miso),
            None => crate::pin::feed_level(signals.miso, true),
        }
        for (pin, signal) in [(Some(clock), signals.clock), (mosi, signals.mosi)] {
            if let Some(pin) = pin {
                pin.output(false);
                pin.follow(signal | ALWAYS_DRIVES);
            }
        }
        Some(Self {
            master: Master::new(Registers { bus, claim }),
            clock,
            mosi,
        })
    }

    /// The transaction of `embedded-hal`, for the device behind `select`. That has to be high, as those
    /// of all other devices.
    pub fn transaction(
        &mut self,
        settings: Settings,
        operations: &mut [Operation<'_, u8>],
        select: &mut impl OutputPin<Error = Infallible>,
        wait: &mut impl Wait,
    ) -> Result<(), Error> {
        self.master.transaction(settings, operations, select, wait)
    }
}

impl Drop for Spi {
    fn drop(&mut self) {
        self.clock.end_output(false);
        if let Some(pin) = self.mosi {
            pin.end_output(false);
        }
    }
}
