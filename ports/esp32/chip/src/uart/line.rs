//! What the driver does with the registers of one UART. The tests give it simulated ones.

use super::{Config, Parity, buffer::Buffer};

/// The registers of one UART, by their offset. Everything is inlined into the interrupt handler,
/// which is in RAM.
pub trait Registers {
    fn read(&self, offset: usize) -> u32;
    fn write(&self, offset: usize, value: u32);
    /// Takes the oldest received byte. Only if there is one.
    fn take_byte(&self) -> u8;
    /// Gives a byte to the sender. Only if there is room.
    fn put_byte(&self, byte: u8);
}

pub mod offset {
    pub const INT_RAW: usize = 0x04;
    pub const INT_STATUS: usize = 0x08;
    pub const INT_ENABLE: usize = 0x0C;
    pub const INT_CLEAR: usize = 0x10;
    pub const CLOCK_DIVIDER: usize = 0x14;
    pub const STATUS: usize = 0x1C;
    pub const CONFIG0: usize = 0x20;
    pub const CONFIG1: usize = 0x24;
    pub const IDLE: usize = 0x40;
    pub const RS485: usize = 0x44;
    pub const SEND_ADDRESSES: usize = 0x5C;
    pub const RECEIVE_ADDRESSES: usize = 0x60;
}
use offset::*;

/// Bits of the interrupt registers.
pub mod event {
    pub const FULL: u32 = 1 << 0;
    pub const SEND_LOW: u32 = 1 << 1;
    pub const PARITY: u32 = 1 << 2;
    pub const FRAME: u32 = 1 << 3;
    pub const OVERFLOW: u32 = 1 << 4;
    /// Nothing has come for a while, but there are bytes in the FIFO.
    pub const PAUSE: u32 = 1 << 8;
    pub const SENT: u32 = 1 << 14;

    pub const DAMAGED: u32 = PARITY | FRAME;
    pub const RECEIVE: u32 = FULL | PAUSE | OVERFLOW | DAMAGED;
    pub const SEND: u32 = SEND_LOW | SENT;
}
use event::*;

/// Of the hardware, in each direction.
pub const FIFO: u32 = 128;
/// Two less than the hardware holds, as in `console`. Then "full" and "empty" always differ, and
/// it does not matter if the last write does not count yet.
pub const SEND_AT_MOST: u32 = FIFO - 2;
/// The sender asks for more once it has fewer bytes than this: 0.3 ms of work at the highest speed.
pub const LOW: u32 = 32;
/// There is this much room by then.
pub const ENOUGH: usize = (SEND_AT_MOST - LOW) as usize;
/// Half of the FIFO, which leaves 0.7 ms to react at the highest speed.
const FULL_AT: u32 = FIFO / 2;
/// In units of 8 bits.
const PAUSE_AFTER: u32 = 2;

const PERIPHERAL_HZ: u32 = 80_000_000;
/// The clock is that of the peripherals, not the slow one.
const FAST_CLOCK: u32 = 1 << 27;
const EIGHT_BITS: u32 = 3 << 2;
const ONE_STOP_BIT: u32 = 1 << 4;
/// Keeps the line high for one more bit after the stop bit.
const LONGER_STOP: u32 = 1 << 2;
const SEND_IDLE: u32 = 0x3FF << 10;

/// The divider in sixteenths, rounded to the nearest.
pub const fn sixteenths(baud: u32) -> u32 {
    ((PERIPHERAL_HZ as u64 * 16 + baud as u64 / 2) / baud as u64) as u32
}

/// Makes the sender's two addresses the same again, for a UART that was just reset. `restart` resets
/// it once more. Its output must not lead to a pin yet.
///
/// A reset forgets how many bytes are left, but keeps both addresses. So after a port was dropped while
/// it was sending, the next bytes would go to one place and the sender would read from another: it
/// would send old bytes. Resetting the FIFO is no way out, because for UART1 that also moves an address
/// of UART2 (section 19.3.3). So this puts in as many bytes as are missing, and `restart` forgets
/// them. All of this was measured on the ESP32.
pub fn align_sender(registers: &impl Registers, restart: impl Fn()) {
    let apart = || {
        let (write, read) = send_addresses(registers);
        write.wrapping_sub(read) % FIFO != 0
    };
    // Once is enough, unless the thread stands still for more than 100 ms right before the reset.
    for _ in 0..4 {
        if !apart() {
            return;
        }
        // The slowest speed, so that only the first of these bytes leaves the FIFO.
        registers.write(CLOCK_DIVIDER, 0xF_FFFF);
        registers.put_byte(0);
        // It leaves within a microsecond, and that moves the other address.
        for _ in 0..1_000 {
            if registers.read(STATUS) >> 16 & 0xFF == 0 {
                break;
            }
        }
        for _ in 0..FIFO {
            if !apart() {
                break;
            }
            registers.put_byte(0);
        }
        restart();
    }
}

/// Sets up a UART that was just reset, and starts to receive if `receives`. The input must already
/// lead to its pin.
pub fn set_up(registers: &impl Registers, config: &Config, receives: bool) {
    registers.write(INT_ENABLE, 0);
    let divider = sixteenths(config.baud);
    registers.write(CLOCK_DIVIDER, divider >> 4 | (divider & 0xF) << 20);
    let parity = match config.parity {
        Parity::None => 0,
        Parity::Even => 2,
        Parity::Odd => 3,
    };
    // The setting for two stop bits is said not to work in this chip (a search result for the maker's
    // forum, esp32.com, "UART2 reception issue using 2 stop bits"). So this takes one, and the delay
    // that belongs to RS-485 for the second.
    registers.write(CONFIG0, FAST_CLOCK | ONE_STOP_BIT | EIGHT_BITS | parity);
    let longer = if config.stop_bits == 2 {
        LONGER_STOP
    } else {
        0
    };
    registers.write(RS485, longer);
    // After a reset, it waits for 256 bits whenever it has run empty.
    registers.write(IDLE, registers.read(IDLE) & !SEND_IDLE);
    registers.write(CONFIG1, 1 << 31 | PAUSE_AFTER << 24 | LOW << 8 | FULL_AT);
    // Reading empties the FIFO. Its reset bit would also touch the other UART (section 19.3.3).
    // Twice its size is enough, unless something is wrong with the hardware.
    for _ in 0..2 * FIFO {
        if received(registers) == 0 {
            break;
        }
        registers.take_byte();
    }
    registers.write(INT_CLEAR, RECEIVE | SEND);
    registers.write(INT_ENABLE, if receives { RECEIVE } else { 0 });
}

/// What the interrupt was about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Woken {
    /// There are new bytes, or a new gap.
    pub reader: bool,
    pub writer: bool,
}

/// Serves the interrupt.
///
/// When the FIFO runs full, new bytes overwrite the oldest ones, and reading it gives the new ones
/// twice. And when a byte was damaged, nobody knows which one. So from then on, everything is
/// dropped until the FIFO is empty.
#[inline(always)]
pub fn handle(registers: &impl Registers, buffer: &Buffer) -> Woken {
    let why = registers.read(INT_STATUS);
    if why & SEND != 0 {
        // Both would come again and again. The thread asks for them each time.
        registers.write(INT_ENABLE, registers.read(INT_ENABLE) & !SEND);
    }
    if why & RECEIVE != 0 {
        // These two are cleared before the bytes are taken. So if another byte is damaged
        // meanwhile, the interrupt comes again, and no error gets lost.
        let mut errors = take_errors(registers);
        let mut dropped = 0u32;
        while received(registers) != 0 {
            let byte = registers.take_byte();
            errors |= take_errors(registers);
            if errors == 0 {
                buffer.store(byte);
            } else {
                dropped = dropped.wrapping_add(1);
            }
        }
        if errors & OVERFLOW != 0 {
            buffer.overflowed();
        }
        if errors & DAMAGED != 0 {
            // The damaged byte itself may not be in the FIFO any more.
            buffer.damaged(if dropped == 0 { 1 } else { dropped });
        }
        // These stay until the FIFO is empty, so they are last.
        registers.write(INT_CLEAR, FULL | PAUSE);
    }
    Woken {
        reader: why & RECEIVE != 0,
        writer: why & SEND != 0,
    }
}

#[inline(always)]
fn take_errors(registers: &impl Registers) -> u32 {
    let errors = registers.read(INT_RAW) & (OVERFLOW | DAMAGED);
    if errors != 0 {
        registers.write(INT_CLEAR, errors);
    }
    errors
}

/// Bytes in the receiver's FIFO.
#[inline(always)]
pub fn received(registers: &impl Registers) -> u32 {
    let addresses = registers.read(RECEIVE_ADDRESSES);
    let (read, write) = (addresses >> 2, addresses >> 13);
    waiting(registers, write, read, 0)
}

/// Bytes that the sender has not begun to send.
pub fn unsent(registers: &impl Registers) -> u32 {
    let (write, read) = send_addresses(registers);
    waiting(registers, write, read, 16)
}

/// Where the next byte goes, and where the sender reads next, with other bits above them. That is the
/// other way round than for the receiver: the low one is always the processor's. Register 19.24 of the
/// manual 5.9 shows the write address in the high part, and that is wrong: after 126 bytes were
/// written and three had left, the ESP32 had 254 in the low part and 131 in the high one.
fn send_addresses(registers: &impl Registers) -> (u32, u32) {
    let addresses = registers.read(SEND_ADDRESSES);
    (addresses >> 2, addresses >> 13)
}

/// The hardware's own number can be too small by one (chip fault 3.17). So this uses the addresses,
/// and the number only tells full from empty, as the list of faults says.
#[inline(always)]
fn waiting(registers: &impl Registers, write: u32, read: u32, number_at: u32) -> u32 {
    match write.wrapping_sub(read) % FIFO {
        0 if registers.read(STATUS) >> number_at & 0xFF != 0 => FIFO,
        count => count,
    }
}

/// How many bytes the sender takes now.
pub fn room(registers: &impl Registers) -> usize {
    SEND_AT_MOST.saturating_sub(unsent(registers)) as usize
}

/// Gives as many of these bytes to the sender as it takes now. Returns how many.
pub fn fill(registers: &impl Registers, bytes: &[u8]) -> usize {
    let count = bytes.len().min(room(registers));
    for &byte in &bytes[..count] {
        registers.put_byte(byte);
    }
    count
}

/// Gives bytes to the sender, or none if there is not room for all of them or for [`ENOUGH`]. So a
/// long text needs few calls. Returns how many it took. After none, [`SEND_LOW`] tells when to try
/// again.
pub fn send(registers: &impl Registers, bytes: &[u8]) -> usize {
    forget(registers, SEND);
    if room(registers) < bytes.len().min(ENOUGH) {
        return 0;
    }
    fill(registers, bytes)
}

/// How far the sender is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sender {
    /// The last bit of the last byte has left.
    Idle,
    /// [`SENT`] has come, but the state is not idle yet. That event does not come a second time, so
    /// look again after the time of a bit. The manual does not say whether this can happen. If it
    /// does, it is most likely the delay that stands for the second stop bit (state 14, `TX_DL1`).
    Ending,
    /// [`SENT`] comes at the end.
    Sending,
}

/// With interrupts masked, because an event between two of these reads would be forgotten.
pub fn sender(registers: &impl Registers) -> Sender {
    let has_ended = registers.read(INT_RAW) & SENT != 0;
    if unsent(registers) != 0 {
        // That was the end of earlier bytes.
        if has_ended {
            forget(registers, SENT);
        }
        return Sender::Sending;
    }
    match state(registers) {
        0 => Sender::Idle,
        _ if has_ended => Sender::Ending,
        _ => Sender::Sending,
    }
}

/// What the sender does now: 0 is idle, and the others are in the manual at `UART_ST_UTX_OUT`.
pub fn state(registers: &impl Registers) -> u32 {
    registers.read(STATUS) >> 24 & 0xF
}

/// Forgets that an event of the sender has happened. Before the look at what it stands for: if it
/// happens after that look, [`listen`] then still reports it.
pub fn forget(registers: &impl Registers, event: u32) {
    registers.write(INT_CLEAR, event & SEND);
}

/// Interrupts once at this event of the sender, or at once if it has happened since [`forget`].
/// With interrupts masked, because the handler changes the same register.
pub fn listen(registers: &impl Registers, event: u32) {
    registers.write(INT_ENABLE, registers.read(INT_ENABLE) | event & SEND);
}
