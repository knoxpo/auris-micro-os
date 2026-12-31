//! 1-Wire, with a sender and a receiver of [`rmt`](crate::rmt) on one pin.
//!
//! The sender pulls the line low or lets go of it, and the receiver measures what the line really
//! did. Both work without the processor for up to eight bits, so interrupts disturb nothing. A thread
//! can sleep meanwhile, for less than a millisecond, or 1.5 ms for a reset.
//!
//! Only the ordinary speed. The line needs a resistor to 3.3 V, about 4.7 kOhm: the pull-up of the
//! chip, which is on too, is far too weak for real wires and devices.
//!
//! Source: the datasheet of the DS18B20 from Analog Devices (formerly Maxim), revision 6, for the
//! times on the line, and the ESP32 Technical Reference Manual 5.9, chapter 30.

pub use auris_one_wire::Error;

use crate::rmt::{self, Channel, Level, Memory, Rmt, State};

#[cfg(test)]
mod tests;

/// How many buses there can be at once.
pub const BUSES: u8 = rmt::ONE_WIRE.len() as u8;

/// Steps of 1 us.
const DIVIDER: u32 = 80;

// All in microseconds.
/// The line is low for this long for a 0. Allowed are 60 to 120.
const ZERO: u32 = 64;
/// And for a 1. Allowed are 1 to 15. Then the line has to rise, and a device that answers with a 0
/// holds it low until at least 15 after the start.
const ONE: u32 = 6;
/// From one bit to the next. Allowed are 60 to 120, and 1 more for the line to rise.
const SLOT: u32 = 72;
/// The line was low for less than this, so it is a 1.
const LIMIT: u32 = 13;
/// Longer than any level inside a byte.
const BYTE_IDLE: u32 = 100;

/// At least 480.
const RESET: u32 = 500;
/// Longer than the reset. After it, the line has to be free for 480 in all.
const RESET_IDLE: u32 = 600;
/// A device waits 15 to 60 before it answers a reset. With some room for slow edges.
const ANSWER_AFTER: core::ops::RangeInclusive<u32> = 10..=80;
/// And answers for 60 to 240. Several devices together can seem a little longer.
const ANSWER: core::ops::RangeInclusive<u32> = 50..=300;

/// After this, the hardware is stuck. The longest step, a reset, takes about 1.5 ms.
pub const LIMIT_US: u64 = 5_000;

/// What the bus waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Reset,
    Bits(u8),
}

/// The bus without its pin. Each step is started, waited for, and finished.
struct Master<B> {
    rmt: Rmt<B>,
    sender: Channel,
    receiver: Channel,
    step: Step,
}

impl<B: Memory> Master<B> {
    /// The sender rests high after this, so the pin can follow it.
    fn new(rmt: Rmt<B>, bus: u8) -> Self {
        let [sender, receiver] = rmt::ONE_WIRE[usize::from(bus)];
        let mut master = Self {
            rmt,
            sender,
            receiver,
            step: Step::Reset,
        };
        master.rmt.rest(sender, DIVIDER);
        master.rmt.stop_receiving(receiver);
        master
    }

    fn start_reset(&mut self) {
        self.step = Step::Reset;
        self.rmt.receive(self.receiver, DIVIDER, RESET_IDLE);
        let high = false;
        let steps = RESET;
        self.rmt.send(self.sender, [Level { high, steps }]);
    }

    /// The lowest `count` bits, 1 to 8, the lowest first.
    fn start_bits(&mut self, bits: u8, count: u8) {
        debug_assert!((1..=8).contains(&count));
        self.step = Step::Bits(count);
        self.rmt.receive(self.receiver, DIVIDER, BYTE_IDLE);
        let levels = (0..count).flat_map(|n| {
            let low = if bits >> n & 1 != 0 { ONE } else { ZERO };
            [(false, low), (true, SLOT - low)].map(|(high, steps)| Level { high, steps })
        });
        self.rmt.send(self.sender, levels);
    }

    fn is_running(&self) -> bool {
        self.rmt.state(self.receiver) == State::Running
    }

    /// Ends the step. `line` is the level of the pin now. Returns the bits, or 0 after a reset.
    // The kernel's script puts code with its waits in RAM otherwise, which this does not need.
    #[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".text.one_wire"))]
    fn finish(&mut self, line: bool) -> Result<u8, Error> {
        let state = self.rmt.state(self.receiver);
        self.rmt.stop_receiving(self.receiver);
        if !line {
            return Err(Error::Shorted);
        }
        match state {
            State::Running => return Err(Error::Stuck),
            State::Failed => return Err(Error::Disturbed),
            State::Ended => {}
        }
        match self.step {
            Step::Reset => self.answer().map(|()| 0),
            Step::Bits(count) => self.bits(count),
        }
    }

    fn answer(&mut self) -> Result<(), Error> {
        let mut levels = self.rmt.levels(self.receiver);
        let [reset, gap, answer, rest] = [(); 4].map(|()| levels.next().unwrap_or(Level::END));
        if reset.high || reset.steps == 0 {
            return Err(Error::Disturbed);
        }
        if gap.steps == 0 {
            return Err(Error::NoDevice);
        }
        let fits = ANSWER_AFTER.contains(&gap.steps) && ANSWER.contains(&answer.steps);
        // Nothing may come after the answer.
        if fits && rest.steps == 0 {
            Ok(())
        } else {
            Err(Error::Disturbed)
        }
    }

    fn bits(&mut self, count: u8) -> Result<u8, Error> {
        let mut levels = self.rmt.levels(self.receiver);
        let mut bits = 0;
        for n in 0..usize::from(count) {
            let [low, high] = [(); 2].map(|()| levels.next().unwrap_or(Level::END));
            // Each bit begins with a low line, and only the last high level has no length.
            let last = n + 1 == usize::from(count);
            if low.high || low.steps == 0 || (high.steps == 0) != last {
                return Err(Error::Disturbed);
            }
            bits |= u8::from(low.steps < LIMIT) << n;
        }
        Ok(bits)
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use core::fmt;

    use super::{BUSES, Error, LIMIT_US, Master};
    use crate::{
        block::Real,
        peripheral::Taken,
        pin::{Pin, Pull, feed_level},
        rmt, timer,
    };

    static TAKEN: Taken = Taken::new();

    /// A bus and its pin. Dropping it lets go of the line.
    pub struct OneWire {
        master: Master<Real>,
        pin: Pin,
        bus: u8,
    }

    impl OneWire {
        /// `bus` is one of [`BUSES`]. The line is free from the start.
        ///
        /// # Panics
        /// If the bus is taken, or if the pin is only an input.
        pub fn new(bus: u8, pin: Pin) -> Self {
            assert!(bus < BUSES, "the chip has no such 1-Wire bus");
            assert!(!pin.is_input_only(), "a bus on a pin that is only an input");
            assert!(TAKEN.take(bus.into()), "the 1-Wire bus is taken");
            let master = Master::new(rmt::get(), bus);
            pin.open_drain(true, Pull::Up);
            pin.feed(master.receiver.signal_in());
            // Last, so that nothing pulls the line low. The sender rests high.
            pin.follow(master.sender.signal_out());
            Self { master, pin, bus }
        }

        /// Resets the devices, and finds out whether any is there.
        pub fn reset(&mut self, wait: impl FnMut(u64)) -> Result<(), Error> {
            self.run(Master::start_reset, wait).map(|_| ())
        }

        /// As `auris_one_wire::Bus::exchange`. `wait` gets a time of `timer`. It returns then, or
        /// when the RMT interrupts for this bus, or earlier.
        pub fn exchange(
            &mut self,
            bits: u8,
            count: u8,
            wait: impl FnMut(u64),
        ) -> Result<u8, Error> {
            self.run(|master| master.start_bits(bits, count), wait)
        }

        fn run(
            &mut self,
            start: impl FnOnce(&mut Master<Real>),
            mut wait: impl FnMut(u64),
        ) -> Result<u8, Error> {
            if !self.pin.read() {
                return Err(Error::Shorted);
            }
            start(&mut self.master);
            let end = timer::now() + LIMIT_US;
            while self.master.is_running() && timer::now() < end {
                self.master.rmt.listen(self.master.receiver);
                wait(end);
            }
            self.master.finish(self.pin.read())
        }
    }

    impl Drop for OneWire {
        fn drop(&mut self) {
            self.pin.input(Pull::Up);
            self.pin.leave_peripheral();
            self.master.rmt.stop_receiving(self.master.receiver);
            feed_level(self.master.receiver.signal_in(), true);
            TAKEN.free(self.bus.into());
        }
    }

    impl fmt::Debug for OneWire {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_tuple("OneWire").field(&self.pin).finish()
        }
    }
}
#[cfg(target_arch = "xtensa")]
pub use registers::OneWire;
