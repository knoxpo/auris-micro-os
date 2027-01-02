//! The types of the board module for outputs that send bits as pulses.

use auris_start_esp32::{io::bits::BitPin, wiring::Pin};

pub use auris_start_esp32::io::bits::ThreadBits;

use crate::ThreadCx;

/// An output that sends bits as long and short pulses, for the driver of a strip of LEDs. A program uses the
/// strip and not this. The line is low at first and after a panic.
#[derive(Debug)]
pub struct BitPulses(BitPin);

impl BitPulses {
    /// The one that the chip has.
    #[doc(hidden)]
    pub fn new(pin: Pin) -> Self {
        Self(BitPin::new(pin))
    }

    /// For a driver in this thread, which sleeps while the hardware sends.
    pub const fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx) -> ThreadBits<'a> {
        self.0.in_thread(cx)
    }
}

#[cfg(feature = "async")]
mod task {
    use super::BitPulses;
    use crate::{
        ThreadCx,
        device::{
            Error,
            bit_output::{BitFormat, BitOutput},
        },
    };

    /// The output of a driver in an async task. It is not async yet: all tasks of the thread wait while it
    /// sends.
    #[derive(Debug)]
    pub struct TaskBits<'a>(&'a mut BitPulses);

    impl<'a> TaskBits<'a> {
        #[doc(hidden)]
        pub const fn __new(pulses: &'a mut BitPulses) -> Self {
            Self(pulses)
        }
    }

    impl BitOutput for TaskBits<'_> {
        async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
            // SAFETY: as for `TaskBus`: safe code of a program runs only in threads, and the kernel stops with
            // a panic if this has to wait with interrupts masked.
            let cx = unsafe { ThreadCx::new() };
            self.0.in_thread(&cx).send_bits(bytes, format).await
        }
    }
}

#[cfg(feature = "async")]
pub use task::TaskBits;
