//! Lets threads sleep while UART1 or UART2 sends, and while they wait for bytes. Both handlers are
//! in RAM, so that no byte gets lost while flash is written. What threads call is in flash, because no
//! thread runs meanwhile, and so it names its section. The rest of this package is in RAM.

use core::{
    fmt,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use auris_chip_esp32::{
    pin::Pin,
    uart::{self, Config, Lost, Port, Sender, Taken, on_interrupt},
};
use auris_kernel::{Deadline, Duration, Semaphore, ThreadCx};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::{in_interrupt, is_over};

/// Why nothing, or not everything, was read or sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UartError {
    /// Nothing came in time, or not all was sent in time. The first part of it may be on its way.
    TimedOut,
    /// Here, bytes are missing in the input. The next read goes on behind them.
    Lost(Lost),
    /// The port has no pin for this direction.
    NoPin,
}

impl fmt::Display for UartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimedOut => f.write_str("the time was over"),
            Self::Lost(lost) => write!(
                f,
                "input is missing: {} bytes that came too fast, {} times more than the hardware holds, \
                 {} bytes with damage",
                lost.buffer_full, lost.fifo_full, lost.damaged
            ),
            Self::NoPin => f.write_str("the port has no pin for this direction"),
        }
    }
}

impl core::error::Error for UartError {}

impl embedded_io::Error for UartError {
    fn kind(&self) -> embedded_io::ErrorKind {
        match self {
            Self::TimedOut => embedded_io::ErrorKind::TimedOut,
            Self::Lost(_) => embedded_io::ErrorKind::InvalidData,
            Self::NoPin => embedded_io::ErrorKind::Unsupported,
        }
    }
}

/// What the interrupt of one port tells its thread.
struct Signals {
    connected: AtomicBool,
    received: Semaphore,
    sent: Semaphore,
}

impl Signals {
    const fn new() -> Self {
        Self {
            connected: AtomicBool::new(false),
            received: Semaphore::with_max(0, 1),
            sent: Semaphore::with_max(0, 1),
        }
    }
}

static ONE: Signals = Signals::new();
static TWO: Signals = Signals::new();

fn port_one() {
    handle(Port::One, &ONE);
}

fn port_two() {
    handle(Port::Two, &TWO);
}

#[inline(always)]
fn handle(port: Port, signals: &Signals) {
    // SAFETY: only the two handlers above use this, for an interrupt of level 2.
    unsafe {
        in_interrupt(|cx| {
            let woken = on_interrupt(port);
            if woken.reader {
                signals.received.release_from_isr(cx);
            }
            if woken.writer {
                signals.sent.release_from_isr(cx);
            }
        })
    }
}

/// UART1 or UART2 with its pins. The bytes that come in wait in a buffer of
/// [`BUFFER`](uart::BUFFER) bytes.
pub struct Uart {
    chip: uart::Uart,
    signals: &'static Signals,
}

impl fmt::Debug for Uart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.chip.fmt(f)
    }
}

impl Uart {
    /// Starts to receive. `None` if somebody has this port already.
    ///
    /// # Panics
    /// If both lines are on one pin, or `tx` is only an input, or no interrupt of level 2 is left.
    #[unsafe(link_section = ".text.uart")]
    pub fn new(port: Port, tx: Option<Pin>, rx: Option<Pin>, config: Config) -> Option<Self> {
        let (signals, handler): (_, fn()) = match port {
            Port::One => (&ONE, port_one),
            Port::Two => (&TWO, port_two),
        };
        if !signals.connected.swap(true, Relaxed) {
            interrupt::connect(uart_source(port), Level::Two, handler);
        }
        let chip = uart::Uart::new(port, tx, rx, config)?;
        Some(Self { chip, signals })
    }

    /// Waits for input and returns how many bytes there are now: at least one, and no more than fit
    /// into `buffer`. For an empty `buffer`, that is 0 at once.
    #[unsafe(link_section = ".text.uart")]
    pub fn read(
        &mut self,
        cx: &ThreadCx,
        buffer: &mut [u8],
        deadline: Deadline,
    ) -> Result<usize, UartError> {
        if !self.chip.receives() {
            return Err(UartError::NoPin);
        }
        if buffer.is_empty() {
            return Ok(0);
        }
        loop {
            match self.chip.take(buffer) {
                Taken::Bytes(count) => return Ok(count),
                Taken::Gap(lost) => return Err(UartError::Lost(lost)),
                Taken::Nothing if is_over(cx, deadline) => return Err(UartError::TimedOut),
                // A signal that is left from before only makes it look once more.
                Taken::Nothing => drop(self.signals.received.acquire(cx, deadline)),
            }
        }
    }

    /// Returns when the hardware has all bytes. The last ones, up to 126, may still be on their
    /// way: see [`flush`](Self::flush).
    #[unsafe(link_section = ".text.uart")]
    pub fn write(
        &mut self,
        cx: &ThreadCx,
        mut bytes: &[u8],
        deadline: Deadline,
    ) -> Result<(), UartError> {
        loop {
            let count = self.write_some(cx, bytes, deadline)?;
            bytes = &bytes[count..];
            if bytes.is_empty() {
                return Ok(());
            }
        }
    }

    /// Returns when the hardware has some of the bytes, and how many. It waits for room for many, so
    /// that a long text needs few turns. On a slow line that can take seconds, so at the deadline it
    /// takes what fits, also if that is only one.
    #[unsafe(link_section = ".text.uart")]
    fn write_some(
        &mut self,
        cx: &ThreadCx,
        bytes: &[u8],
        deadline: Deadline,
    ) -> Result<usize, UartError> {
        if !self.chip.sends() {
            return Err(UartError::NoPin);
        }
        loop {
            let count = self.chip.send(bytes);
            if count > 0 || bytes.is_empty() {
                return Ok(count);
            }
            if is_over(cx, deadline) {
                return match self.chip.send_what_fits(bytes) {
                    0 => Err(UartError::TimedOut),
                    count => Ok(count),
                };
            }
            self.wait_to_send(cx, deadline, uart::Uart::listen_for_room);
        }
    }

    /// Waits until the last bit has left.
    #[unsafe(link_section = ".text.uart")]
    pub fn flush(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<(), UartError> {
        if !self.chip.sends() {
            return Err(UartError::NoPin);
        }
        // If the end was reported and the sender is not idle, only the second stop bit can be left.
        // After so many looks, the report was one of earlier bytes, or something is wrong with the
        // hardware. Then it waits for the next report, or for the time of two bytes.
        let mut looks = 4;
        loop {
            let sender = self.chip.sender();
            if sender == Sender::Idle {
                return Ok(());
            }
            if is_over(cx, deadline) {
                return Err(UartError::TimedOut);
            }
            if sender == Sender::Sending {
                self.wait_to_send(cx, deadline, uart::Uart::listen_for_end);
            } else if looks > 0 {
                looks -= 1;
                self.sleep_to_send(cx, deadline, self.chip.config().bit_us());
            } else {
                self.chip.forget_end();
            }
        }
    }

    fn wait_to_send(&mut self, cx: &ThreadCx, deadline: Deadline, listen: fn(&mut uart::Uart)) {
        // Everything has left by then, with or without an interrupt. The byte that is being sent is
        // not counted as unsent, and one more is for the stop bits and for rounding.
        let time = self.chip.config().time_us(self.chip.unsent() + 2);
        listen(&mut self.chip);
        self.sleep_to_send(cx, deadline, time);
    }

    /// Until an interrupt of the sender, or for this time in microseconds.
    fn sleep_to_send(&self, cx: &ThreadCx, deadline: Deadline, time: u64) {
        let end = Deadline::at(cx.now() + Duration::from_micros(time));
        // A signal that is left from before only makes it look once more.
        let _ = self.signals.sent.acquire(cx, deadline.min(end));
    }

    /// The port for code that takes the traits of `embedded-io`, in this thread. Those know no
    /// deadline, so each single `read`, `write` and `flush` has this long. `read_exact` and
    /// `write_all` make several of them. If `read_exact` fails, the bytes it had are gone.
    pub fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx, limit: Duration) -> ThreadUart<'a> {
        ThreadUart {
            uart: self,
            cx,
            limit,
        }
    }
}

fn uart_source(port: Port) -> auris_chip_esp32::interrupt::Source {
    port.peripheral()
        .source()
        .expect("both ports have an interrupt")
}

/// A [`Uart`] in one thread, with the traits `Read` and `Write` of `embedded-io`.
pub struct ThreadUart<'a> {
    uart: &'a mut Uart,
    cx: &'a ThreadCx,
    limit: Duration,
}

impl ThreadUart<'_> {
    fn deadline(&self) -> Deadline {
        Deadline::at(self.cx.now() + self.limit)
    }
}

impl embedded_io::ErrorType for ThreadUart<'_> {
    type Error = UartError;
}

impl embedded_io::Read for ThreadUart<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, UartError> {
        let deadline = self.deadline();
        self.uart.read(self.cx, buffer, deadline)
    }
}

impl embedded_io::Write for ThreadUart<'_> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize, UartError> {
        let deadline = self.deadline();
        self.uart.write_some(self.cx, bytes, deadline)
    }

    fn flush(&mut self) -> Result<(), UartError> {
        let deadline = self.deadline();
        self.uart.flush(self.cx, deadline)
    }
}
