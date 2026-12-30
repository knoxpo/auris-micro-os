//! Lets a thread sleep until a pulse input has a whole signal.
//!
//! What names its section is in flash, unlike the rest of this package: no thread runs while flash is
//! written.

use auris_chip_esp32::{
    pin::{Pin, Pull},
    pulse::{Error, Pulse, Receiver, Wave},
};
use auris_kernel::{Deadline, Duration, ThreadCx};

use crate::{is_over, rmt};

/// A pin whose levels are measured. Between two calls, it measures nothing.
#[derive(Debug)]
pub struct PulseInput {
    receiver: Receiver,
    /// Its place in `rmt::RECEIVERS`.
    number: usize,
}

impl PulseInput {
    /// # Panics
    /// As [`Receiver::new`] does.
    #[unsafe(link_section = ".text.pulse")]
    pub fn new(pin: Pin, pull: Pull, input: u8, longest_us: u32) -> Self {
        Self {
            receiver: Receiver::new(pin, pull, input, longest_us),
            number: input.into(),
        }
    }

    /// Waits for one signal and returns its levels, the first one after its first edge. It is over
    /// when the level has not changed for the longest time that was set up. That last level is not
    /// among them. If the level changed once and stayed, there are none.
    ///
    /// The deadline is for the whole signal and its end. The thread sleeps meanwhile.
    #[unsafe(link_section = ".text.pulse")]
    pub fn capture<'b>(
        &mut self,
        cx: &ThreadCx,
        buffer: &'b mut [Pulse],
        deadline: Deadline,
    ) -> Result<&'b [Pulse], Error> {
        // The clock of the RMT stops in sleep. How long this may take is up to the program.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("pulse", crate::awake::NO_LIMIT);
        rmt::connect();
        self.receiver.start();
        while self.receiver.is_running() && !is_over(cx, deadline) {
            self.receiver.listen();
            rmt::wait(cx, self.number, deadline);
        }
        self.receiver.take(buffer)
    }

    /// Measures a signal that repeats, such as that of PWM: the average of the periods that the
    /// hardware caught, up to 127 of them. Each level has to be shorter than the longest time that
    /// was set up. A level that never changes is [`Error::TimedOut`].
    ///
    /// The thread looks after 1 ms, and then less and less often, and sleeps in between.
    #[unsafe(link_section = ".text.pulse")]
    pub fn measure(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<Wave, Error> {
        const FIRST: Duration = Duration::from_millis(1);
        const LONGEST: Duration = Duration::from_millis(16);
        // Longer than a period of the slowest signal.
        const WHOLE: Duration = Duration::from_millis(200);
        // The clock of the RMT stops in sleep. How long this may take is up to the program.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("pulse", crate::awake::NO_LIMIT);
        let mut settle = FIRST;
        loop {
            self.receiver.start();
            let mut pause = FIRST;
            while !self.receiver.has_some() && !is_over(cx, deadline) {
                self.sleep(cx, pause, deadline);
                pause = LONGEST.min(twice(pause));
            }
            // The first level can be there without the second one. A look ends the measurement, so
            // the next one waits for longer.
            self.sleep(cx, settle, deadline);
            settle = WHOLE.min(twice(settle));
            if let Some(wave) = self.receiver.take_wave() {
                return Ok(wave);
            }
            if is_over(cx, deadline) {
                return Err(Error::TimedOut);
            }
        }
    }

    /// Nothing listens now, so only the time ends this, or once a signal that was left.
    fn sleep(&self, cx: &ThreadCx, time: Duration, deadline: Deadline) {
        rmt::wait(cx, self.number, deadline.min(Deadline::at(cx.now() + time)));
    }
}

const fn twice(time: Duration) -> Duration {
    Duration::from_micros(2 * time.as_micros())
}
