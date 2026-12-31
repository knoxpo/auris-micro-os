//! The types of the board module for pulse inputs.

use auris_start_esp32::{io::pulse, wiring::Pin};

pub use pulse::{Error as PulseError, Pulse, Wave};

use super::Pull;
use crate::{Deadline, ThreadCx};

/// Measures how long a pin is high and low. The hardware does that, so interrupts and other threads
/// change nothing. Pulses below 1 us are taken for noise and ignored.
///
/// Between two calls, nothing is measured. A signal that has already begun looks like a shorter one,
/// so a program has to check what it gets.
#[derive(Debug)]
pub struct PulseInput(pulse::PulseInput);

impl PulseInput {
    /// `input` is that of the chip.
    #[doc(hidden)]
    pub fn new(pin: Pin, pull: Pull, input: u8, longest_us: u32) -> Self {
        Self(pulse::PulseInput::new(pin, pull, input, longest_us))
    }

    /// Waits for one signal and returns its levels, the first one after its first edge. A signal is
    /// over when the level has not changed for `longest_us` of the board file. That last level is not
    /// among them, so there are none if the level changed once and stayed.
    ///
    /// The deadline is for the whole signal and its end. The thread sleeps meanwhile. If pulses were
    /// lost, there is an error and not a part of the signal.
    pub fn capture<'b>(
        &mut self,
        cx: &ThreadCx,
        buffer: &'b mut [Pulse],
        deadline: Deadline,
    ) -> Result<&'b [Pulse], PulseError> {
        self.0.capture(cx, buffer, deadline)
    }

    /// Measures a signal that repeats, such as that of a fan or of PWM: the average of up to 127
    /// periods. Each level has to be shorter than `longest_us` of the board file. Without one whole
    /// period by the deadline, it is [`PulseError::TimedOut`]. The thread sleeps meanwhile.
    pub fn measure(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<Wave, PulseError> {
        self.0.measure(cx, deadline)
    }
}
