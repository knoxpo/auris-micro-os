//! Pulse capture: how long a pin was high and low, measured by a receiver of [`rmt`](crate::rmt).
//!
//! The receiver starts with the first edge and ends when the pin has not changed for the longest
//! level. So the last level has no length. Pulses below 1 us are ignored. While another receiver is
//! read, the end can come up to 25 us later, so a level that is too long by less than that can still
//! count as one, with its true length.
//!
//! Source: ESP32 Technical Reference Manual 5.9, chapter 30, and what [`rmt`](crate::rmt) names as
//! measured. The driver makes sure itself that the end of the signal is there.

use core::ops::RangeInclusive;

use crate::rmt::{self, Channel, LONGEST, Memory, PUT_OFF, Rmt, State, WORDS};

#[cfg(test)]
mod tests;

/// How many pins can be measured at once.
pub const INPUTS: u8 = rmt::PULSES.len() as u8;

/// The longest level that an input can be set up for. A level has 15 bits in the memory, and a step
/// at most 255 cycles of the 80 MHz clock.
pub const LONGEST_US: RangeInclusive<u32> = 10..=98_000;

/// How many levels one signal can have. One more place is for its end.
pub const MOST_PULSES: usize = 2 * WORDS * rmt::PULSES[0].blocks as usize - 1;

/// How long a pin was high or low.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pulse {
    /// Whether it was high.
    pub high: bool,
    /// How long, in nanoseconds.
    pub ns: u32,
}

impl Pulse {
    /// How long, in whole microseconds.
    pub const fn us(self) -> u32 {
        (self.ns + 500) / 1000
    }
}

/// A signal that repeats, such as that of PWM. All times are averages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wave {
    /// How long it is high in each period, in nanoseconds.
    pub high_ns: u32,
    /// And how long it is low.
    pub low_ns: u32,
}

impl Wave {
    /// From one rise to the next, in nanoseconds.
    pub const fn period_ns(self) -> u32 {
        self.high_ns + self.low_ns
    }

    /// The frequency, in thousandths of 1 Hz.
    pub const fn millihertz(self) -> u32 {
        (1_000_000_000_000 / self.period_ns() as u64) as u32
    }
}

/// Why there are no pulses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Nothing came, it did not end, or it does not repeat.
    TimedOut,
    /// The signal had more levels than the buffer or the hardware holds, so some are lost. There can
    /// be 255 of them.
    TooLong,
}

/// How long a step is, so that the longest level just fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Scale {
    /// Cycles of 12.5 ns.
    divider: u32,
    idle: u32,
}

impl Scale {
    /// `None` outside of [`LONGEST_US`].
    pub const fn new(longest_us: u32) -> Option<Self> {
        if longest_us < *LONGEST_US.start() || longest_us > *LONGEST_US.end() {
            return None;
        }
        let cycles = longest_us * 80;
        // Two steps less than fit, because the idle time is rounded up and gets one more below.
        let divider = (cycles + PUT_OFF).div_ceil(LONGEST - 2);
        // One more, because a level that starts within a step can seem that much longer.
        let idle = cycles.div_ceil(divider) + 1;
        Some(Self { divider, idle })
    }

    const fn ns(self, steps: u32) -> u32 {
        // 32,767 steps of 255 cycles of 25 half nanoseconds fit into 32 bits.
        (steps * self.divider * 25).div_ceil(2)
    }
}

/// One receiver.
pub(crate) struct Recorder<B> {
    rmt: Rmt<B>,
    channel: Channel,
    scale: Scale,
    /// Where the receiver was when it started.
    place: u32,
}

impl<B: Memory> Recorder<B> {
    pub fn new(rmt: Rmt<B>, input: u8, scale: Scale) -> Self {
        Self {
            rmt,
            channel: rmt::PULSES[usize::from(input)],
            scale,
            place: 0,
        }
    }

    pub fn start(&mut self) {
        let Scale { divider, idle } = self.scale;
        self.rmt.receive(self.channel, divider, idle);
        self.place = self.rmt.place(self.channel);
    }

    pub fn is_running(&self) -> bool {
        self.rmt.state(self.channel) == State::Running
    }

    pub fn listen(&mut self) {
        self.rmt.listen(self.channel);
    }

    pub fn stop(&mut self) {
        self.rmt.stop_receiving(self.channel);
    }

    /// Whether there is anything yet. It may be less than a whole period.
    pub fn has_some(&self) -> bool {
        !self.is_running() || self.rmt.place(self.channel) != self.place
    }

    /// Stops, and hands out the signal if all of it is there.
    pub fn take<'b>(&mut self, buffer: &'b mut [Pulse]) -> Result<&'b [Pulse], Error> {
        let state = self.rmt.state(self.channel);
        self.stop();
        let (mut count, mut ended, mut before) = (0, false, None);
        for level in self.rmt.levels(self.channel) {
            if level.steps == 0 {
                ended = true;
                // The levels take turns, and the end has one too. If not, the only level is a leftover.
                if before == Some(level.high) {
                    count -= 1;
                }
                break;
            }
            if let Some(pulse) = buffer.get_mut(count) {
                *pulse = Pulse {
                    high: level.high,
                    ns: self.scale.ns(level.steps),
                };
            }
            count += 1;
            before = Some(level.high);
        }
        // Without an end, levels are lost. The hardware reports a full memory also if the end was the
        // last that fitted, so that alone says nothing.
        if !ended {
            return Err(Error::TooLong);
        }
        if state == State::Running {
            return Err(Error::TimedOut);
        }
        buffer.get(..count).ok_or(Error::TooLong)
    }

    /// Stops, and takes the average of the periods that are there. `None` if there is no whole one.
    pub fn take_wave(&mut self) -> Option<Wave> {
        self.stop();
        let mut levels = self.rmt.levels(self.channel);
        let (mut sums, mut periods, mut high_first) = ([0; 2], 0, false);
        while let (Some(one), Some(other)) = (levels.next(), levels.next()) {
            // Not written yet, or the end.
            if one.steps == 0 || other.steps == 0 {
                break;
            }
            if periods == 0 {
                high_first = one.high;
            }
            sums[0] += u64::from(one.steps);
            sums[1] += u64::from(other.steps);
            periods += 1;
        }
        if periods == 0 {
            return None;
        }
        // A step is `divider` times 12.5 ns.
        let half_ns = u64::from(self.scale.divider) * 25;
        let average = |sum: u64| (sum * half_ns / (2 * periods)) as u32;
        let (one, other) = (average(sums[0]), average(sums[1]));
        let (high_ns, low_ns) = if high_first {
            (one, other)
        } else {
            (other, one)
        };
        Some(Wave { high_ns, low_ns })
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use core::fmt;

    use super::{Error, INPUTS, Pulse, Recorder, Scale, Wave};
    use crate::{
        block::Real,
        peripheral::Taken,
        pin::{Pin, Pull, feed_level},
        rmt,
    };

    static TAKEN: Taken = Taken::new();

    /// This input measures what is on this pin from now on, until it is set up again. The pin itself
    /// stays as it is. For tests without wires: it can be an output.
    ///
    /// # Panics
    /// If there is no such input.
    pub fn hear(input: u8, pin: Pin) {
        pin.feed(rmt::PULSES[usize::from(input)].signal_in());
    }

    /// A pin whose levels are measured. This has the parts, and `auris-kernel-esp32` the waiting:
    /// start, wait until it no longer runs, and take.
    pub struct Receiver {
        recorder: Recorder<Real>,
        pin: Pin,
        input: u8,
    }

    impl Receiver {
        /// `input` is one of [`INPUTS`]. `longest_us` is the longest level inside a signal.
        ///
        /// # Panics
        /// If the input is taken, if `longest_us` is none of [`LONGEST_US`](super::LONGEST_US), and
        /// as [`Pin::input`] does.
        pub fn new(pin: Pin, pull: Pull, input: u8, longest_us: u32) -> Self {
            assert!(input < INPUTS, "the chip has no such pulse input");
            let scale = Scale::new(longest_us).expect("the RMT cannot measure this length");
            assert!(TAKEN.take(input.into()), "the pulse input is taken");
            let recorder = Recorder::new(rmt::get(), input, scale);
            pin.input(pull);
            pin.feed(recorder.channel.signal_in());
            Self {
                recorder,
                pin,
                input,
            }
        }

        /// Waits for a signal from now on, and forgets the last one.
        pub fn start(&mut self) {
            self.recorder.start();
        }

        /// It waits for the first edge, or for the end of the signal.
        pub fn is_running(&self) -> bool {
            self.recorder.is_running()
        }

        /// Interrupts once when it no longer runs.
        pub fn listen(&mut self) {
            self.recorder.listen();
        }

        /// Whether a level was measured since the start.
        pub fn has_some(&self) -> bool {
            self.recorder.has_some()
        }

        /// Stops, and hands out the signal if all of it is there.
        pub fn take<'b>(&mut self, buffer: &'b mut [Pulse]) -> Result<&'b [Pulse], Error> {
            self.recorder.take(buffer)
        }

        /// Stops, and takes the average of what is there. `None` if there is no whole period.
        pub fn take_wave(&mut self) -> Option<Wave> {
            self.recorder.take_wave()
        }
    }

    impl Drop for Receiver {
        fn drop(&mut self) {
            self.recorder.stop();
            feed_level(self.recorder.channel.signal_in(), true);
            TAKEN.free(self.input.into());
        }
    }

    impl fmt::Debug for Receiver {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_tuple("Receiver").field(&self.pin).finish()
        }
    }
}
#[cfg(target_arch = "xtensa")]
pub use registers::{Receiver, hear};
