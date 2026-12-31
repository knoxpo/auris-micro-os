//! The types of the board module for UART1 and UART2.

use auris_start_esp32::{io::uart as chip, wiring::Pin};

/// What is missing at one place of the input.
pub use chip::Lost as LostInput;
/// A bit after each byte that shows whether one of the others was damaged.
pub use chip::Parity;
/// A [`Uart`] in one thread, for code that takes the traits of `embedded-io`.
pub use chip::ThreadUart;
/// Why nothing, or not everything, was read or sent.
pub use chip::UartError;

use crate::{Deadline, Duration, ThreadCx};

/// A device on a serial line. It receives from the start, also while flash is written, and
/// the bytes wait in a buffer of 512. One thread has it.
#[derive(Debug)]
pub struct Uart(chip::Uart);

impl Uart {
    /// Waits for input and returns how many bytes there are now: at least one, and no more than fit
    /// into `buffer`. For an empty `buffer`, that is 0 at once.
    ///
    /// If bytes were dropped or damaged, this first returns those before that place, then
    /// [`UartError::Lost`] once, and only then those behind it.
    pub fn read(
        &mut self,
        cx: &ThreadCx,
        buffer: &mut [u8],
        deadline: Deadline,
    ) -> Result<usize, UartError> {
        self.0.read(cx, buffer, deadline)
    }

    /// Returns when the hardware has all bytes. The last ones, up to 126, may still be on their
    /// way: see [`flush`](Self::flush).
    pub fn write(
        &mut self,
        cx: &ThreadCx,
        bytes: &[u8],
        deadline: Deadline,
    ) -> Result<(), UartError> {
        self.0.write(cx, bytes, deadline)
    }

    /// Waits until the last bit has left.
    pub fn flush(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<(), UartError> {
        self.0.flush(cx, deadline)
    }

    /// The port for code that takes the traits `Read` and `Write` of `embedded-io`, in this thread.
    /// Those know no deadline, so each single `read`, `write` and `flush` has this long, and one that
    /// takes longer is an error. A `write` takes less than all if there is room for some.
    ///
    /// `read_exact` and `write_all` make several of these calls, and can take that long for each. If
    /// `read_exact` fails, the bytes that it had already are gone. So [`read`](Self::read) with one
    /// deadline is better for an answer that has to come in time.
    pub fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx, limit: Duration) -> ThreadUart<'a> {
        self.0.in_thread(cx, limit)
    }
}

/// Only for the code that `board!` makes.
#[doc(hidden)]
pub fn __uart(
    number: u8,
    tx: Option<Pin>,
    rx: Option<Pin>,
    baud: u32,
    parity: Parity,
    stop_bits: u8,
) -> Uart {
    Uart(chip::uart(number, tx, rx, baud, parity, stop_bits))
}
