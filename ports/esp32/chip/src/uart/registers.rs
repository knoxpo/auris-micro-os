//! The real registers, pins and interrupts of UART1 and UART2.

use super::{
    Config, Port, Taken,
    buffer::Buffer,
    line::{self, Registers, Woken, event},
};
use crate::{
    cpu,
    peripheral::Claim,
    pin::{Pin, Pull, feed_level},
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
        cpu::masked(|| unsafe { reg::read(self.0.base()) } as u8)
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
#[derive(Debug)]
pub struct Uart {
    port: Port,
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
            Some(pin) => {
                let pull = if pin.is_input_only() {
                    Pull::None
                } else {
                    Pull::Up
                };
                pin.input(pull);
                pin.feed(port.signal());
            }
            None => feed_level(port.signal(), true),
        }
        // Until now, the input was another pin, so the receiver may be in the middle of something.
        claim.restart();
        port.buffer().clear();
        line::set_up(&Real(port), &config, rx.is_some());
        if let Some(pin) = tx {
            // Not `output_from`: a sender that is idle is high, and after a panic the hardware may
            // finish the bytes that it has. Cutting one off would look like another byte.
            pin.output(true);
            pin.follow(port.signal());
        }
        Some(Self {
            port,
            config,
            sends: tx,
            receives: rx.is_some(),
            _claim: claim,
        })
    }

    pub const fn port(&self) -> Port {
        self.port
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
        self.port.buffer().take(out)
    }

    /// Bytes that the hardware has not begun to send.
    pub fn unsent(&self) -> u32 {
        line::unsent(&Real(self.port))
    }

    /// Gives bytes to the hardware, or none if it would take too few: it has to have room for all,
    /// or for most of what it can hold. So a long text needs few calls. Returns how many it took.
    /// After none, [`listen_for_room`](Self::listen_for_room) tells when to try again.
    pub fn send(&mut self, bytes: &[u8]) -> usize {
        let registers = Real(self.port);
        line::forget(&registers, event::SEND_LOW);
        if line::room(&registers) < bytes.len().min(line::ENOUGH) {
            return 0;
        }
        line::fill(&registers, bytes)
    }

    /// Interrupts once there is room for more.
    pub fn listen_for_room(&mut self) {
        cpu::masked(|| line::listen(&Real(self.port), event::SEND_LOW));
    }

    /// Whether the last bit has left. If not, [`listen_for_end`](Self::listen_for_end) tells when to
    /// ask again.
    pub fn is_sent(&mut self) -> bool {
        let registers = Real(self.port);
        line::forget(&registers, event::SENT);
        line::is_sent(&registers)
    }

    /// Interrupts once everything has left.
    pub fn listen_for_end(&mut self) {
        cpu::masked(|| line::listen(&Real(self.port), event::SENT));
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
