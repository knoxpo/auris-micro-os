//! The real registers, pins and interrupts of UART1 and UART2.

use core::fmt;

use super::{
    Config, Port, Taken,
    buffer::Buffer,
    line::{self, Registers, Sender, Woken, event},
};
use crate::{
    cpu,
    peripheral::Claim,
    pin::{Pin, feed_level},
    reg,
};

static ONE: Buffer = Buffer::new();
static TWO: Buffer = Buffer::new();

impl Port {
    #[inline(always)]
    fn buffer(self) -> &'static Buffer {
        match self {
            Self::One => &ONE,
            Self::Two => &TWO,
        }
    }

    /// The sender's FIFO at its second address. Writes through the usual one can get lost (chip
    /// fault 3.3), and reads through this one do not work.
    const fn send_address(self) -> usize {
        match self {
            Self::One => 0x6001_0000,
            Self::Two => 0x6002_E000,
        }
    }
}

struct Real(Port);

impl Registers for Real {
    #[inline(always)]
    fn read(&self, offset: usize) -> u32 {
        // SAFETY: a register of a UART that this driver has. Reading none of them changes anything.
        unsafe { reg::read(self.0.base() + offset) }
    }

    #[inline(always)]
    fn write(&self, offset: usize, value: u32) {
        // SAFETY: a register of a UART that this driver has.
        unsafe { reg::write(self.0.base() + offset, value) }
    }

    /// An interrupt during this read can stop the bus for good (chip fault 3.21).
    #[inline(always)]
    fn take_byte(&self) -> u8 {
        // SAFETY: only this driver takes bytes, and it checked that there is one.
        cpu::masked_whole(|| unsafe { reg::read(self.0.base()) } as u8)
    }

    #[inline(always)]
    fn put_byte(&self, byte: u8) {
        // SAFETY: only this driver sends, and it checked that there is room.
        unsafe { reg::write(self.0.send_address(), u32::from(byte)) }
    }
}

/// The handler for the interrupt of this port. In RAM, so that input survives a flash write.
#[unsafe(link_section = ".rwtext.auris.uart")]
pub fn on_interrupt(port: Port) -> Woken {
    // Two calls, so that the compiler knows each address and puts no table into flash.
    match port {
        Port::One => line::handle(&Real(Port::One), &ONE),
        Port::Two => line::handle(&Real(Port::Two), &TWO),
    }
}

/// This port receives what is on this pin from now on, until it is set up again. The pin itself stays
/// as it is. For tests without wires: it can be the output of this port or of the other one.
pub fn hear(port: Port, pin: Pin) {
    pin.feed(port.signal());
}

/// One of the two UARTs with its pins. Nothing here waits.
pub struct Uart {
    port: Port,
    /// Chosen once in [`new`](Self::new), where the compiler mostly knows the port. If each call
    /// chose it, a program with one port would have the buffer of the other one too.
    buffer: &'static Buffer,
    config: Config,
    sends: Option<Pin>,
    receives: bool,
    _claim: Claim,
}

impl Uart {
    /// Starts to receive, and sets the line to the device high, which means that nothing is sent.
    /// An input gets the pull-up of its pin, so that a missing device is quiet, but pins 34 to 39
    /// have none. `None` if somebody has this port already.
    ///
    /// The interrupt of the port must already lead to [`on_interrupt`].
    ///
    /// # Panics
    /// If both lines are on one pin, or `tx` is only an input.
    pub fn new(port: Port, tx: Option<Pin>, rx: Option<Pin>, config: Config) -> Option<Self> {
        assert!(tx.is_none() || tx != rx, "two lines on one pin");
        let claim = Claim::take(port.peripheral())?;
        match rx {
            Some(pin) => pin.input_to(port.signal()),
            None => feed_level(port.signal(), true),
        }
        // Until now, the input was another pin, so the receiver may be in the middle of something.
        claim.restart();
        line::align_sender(&Real(port), || claim.restart());
        let buffer = port.buffer();
        buffer.clear();
        line::set_up(&Real(port), &config, rx.is_some());
        if let Some(pin) = tx {
            // Not `output_from`: a sender that is idle is high, and after a panic the hardware may
            // finish the bytes that it has. Cutting one off would look like another byte.
            pin.output(true);
            pin.follow(port.signal());
        }
        Some(Self {
            port,
            buffer,
            config,
            sends: tx,
            receives: rx.is_some(),
            _claim: claim,
        })
    }

    pub const fn config(&self) -> &Config {
        &self.config
    }

    /// Whether it has a pin to send.
    pub const fn sends(&self) -> bool {
        self.sends.is_some()
    }

    /// Whether it has a pin to receive.
    pub const fn receives(&self) -> bool {
        self.receives
    }

    /// The oldest bytes that came in, or the place where some are missing.
    pub fn take(&mut self, out: &mut [u8]) -> Taken {
        self.buffer.take(out)
    }

    /// Bytes that the hardware has not begun to send.
    pub fn unsent(&self) -> u32 {
        line::unsent(&Real(self.port))
    }

    /// Gives bytes to the hardware, or none if it would take too few: it has to have room for all,
    /// or for most of what it can hold. So a long text needs few calls. Returns how many it took.
    /// After none, [`listen_for_room`](Self::listen_for_room) tells when to try again.
    pub fn send(&mut self, bytes: &[u8]) -> usize {
        line::send(&Real(self.port), bytes)
    }

    /// Gives as many of these bytes to the hardware as it has room for, also if that is only one.
    pub fn send_what_fits(&mut self, bytes: &[u8]) -> usize {
        line::fill(&Real(self.port), bytes)
    }

    /// Interrupts once there is room for more.
    pub fn listen_for_room(&mut self) {
        cpu::masked(|| line::listen(&Real(self.port), event::SEND_LOW));
    }

    /// Whether the last bit has left. If it is [`Sender::Sending`],
    /// [`listen_for_end`](Self::listen_for_end) tells when to ask again.
    pub fn sender(&mut self) -> Sender {
        cpu::masked(|| line::sender(&Real(self.port)))
    }

    /// After this, [`sender`](Self::sender) does not say [`Sender::Ending`] until the next report.
    pub fn forget_end(&mut self) {
        line::forget(&Real(self.port), event::SENT);
    }

    /// Whether the last bit has left.
    pub fn is_sent(&mut self) -> bool {
        self.sender() == Sender::Idle
    }

    /// Whether the hardware has reported the end of the bytes, and what the sender does then: 0 is
    /// idle. For tests, because the manual does not give the order.
    pub fn end_and_state(&self) -> (bool, u32) {
        let registers = Real(self.port);
        // In this order, so that the state is never older than the report.
        let has_ended = registers.read(line::offset::INT_RAW) & event::SENT != 0;
        (has_ended, line::state(&registers))
    }

    /// Interrupts once everything has left.
    pub fn listen_for_end(&mut self) {
        cpu::masked(|| line::listen(&Real(self.port), event::SENT));
    }
}

impl fmt::Debug for Uart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Uart")
            .field("port", &self.port)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl Drop for Uart {
    /// What was not sent yet is lost. The line to the device stays high.
    fn drop(&mut self) {
        Real(self.port).write(line::offset::INT_ENABLE, 0);
        if let Some(pin) = self.sends {
            pin.end_output(true);
        }
        feed_level(self.port.signal(), true);
    }
}

/// Whether one of the two ports is in the middle of its bytes. Sleep would cut them off.
///
/// With interrupts masked, because a thread could end the port meanwhile.
#[cfg(feature = "sleep")]
pub fn any_sends() -> bool {
    any(|registers| line::unsent(registers) != 0 || line::state(registers) != 0)
}

/// Whether one of them receives. In light sleep its clock stops, and what comes is lost.
///
/// With interrupts masked, as [`any_sends`].
#[cfg(feature = "light-sleep")]
pub fn any_receives() -> bool {
    any(|registers| registers.read(line::offset::INT_ENABLE) & event::RECEIVE != 0)
}

#[cfg(feature = "sleep")]
fn any(is: impl Fn(&Real) -> bool) -> bool {
    [Port::One, Port::Two]
        .into_iter()
        .any(|port| crate::peripheral::is_taken(port.peripheral()) && is(&Real(port)))
}
