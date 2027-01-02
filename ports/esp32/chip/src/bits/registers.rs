//! The registers of I2S1, its DMA, and the handler that fills the ring.

use core::{cell::UnsafeCell, hint::spin_loop};

use super::stream::{PIECE, PIECES, Stream, due_us};
use crate::{
    cpu,
    interrupt::Source,
    peripheral::{Claim, Peripheral},
    pin::Pin,
    reg, timer,
};

const BASE: usize = 0x3FF6_D000;
const CONF: usize = BASE + 0x08;
const INT_ENABLE: usize = BASE + 0x14;
const INT_CLEAR: usize = BASE + 0x18;
const FIFO_CONF: usize = BASE + 0x20;
const CONF_CHANNEL: usize = BASE + 0x2C;
const OUT_LINK: usize = BASE + 0x30;
/// The list entry that was read last and that says it is the end of something, as each of ours does.
const OUT_READ: usize = BASE + 0x38;
const DMA_CONF: usize = BASE + 0x60;
const CONF2: usize = BASE + 0xA8;
const CLOCK_CONF: usize = BASE + 0xAC;
const RATE_CONF: usize = BASE + 0xB0;

// Of `CONF`. The right channel first, and in the upper half of the FIFO, so that the words leave in the
// order of the memory.
const RESETS: u32 = 1 << 0 | 1 << 2;
const START: u32 = 1 << 4;
const ORDER: u32 = 1 << 8 | 1 << 16;
/// Of `FIFO_CONF`: two channels of 32 bits, from the DMA, which keeps at least 32 words in the FIFO.
const FIFO: u32 = 1 << 19 | 2 << 13 | 1 << 12 | 32 << 6;
/// Of `CLOCK_CONF` and `RATE_CONF`: 160 MHz by 25 and by 2 is 3.2 MHz. Whole numbers, because the manual
/// advises against a fraction. 32 bits for each channel.
const CLOCK: u32 = 1 << 20 | 1 << 14 | 25;
const RATE: u32 = 32 << 12 | 2;
/// Of `DMA_CONF`.
const DMA_RESET: u32 = 1 << 1;
/// Of the interrupts: a piece was read.
const PIECE_READ: u32 = 1 << 12;
/// Of `OUT_LINK`.
const LINK_START: u32 = 1 << 29;
/// The DMA knows only so many bits of an address.
const ADDRESS: usize = 0xF_FFFF;

/// Of a list entry: it belongs to the DMA, interrupts once it is read, and has this many bytes.
const ENTRY: u32 = 1 << 31 | 1 << 30 | (4 * PIECE as u32) << 12 | 4 * PIECE as u32;

/// The data output of I2S1 in the GPIO matrix.
const SIGNAL: u32 = 189;

pub const SOURCE: Source = Source::I2S1;

/// How a frame ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// It has not.
    Running,
    /// All of it was on the line, and the line has rested.
    Sent,
    /// An interrupt came too late to fill the ring, so the rest was not sent.
    Late,
}

#[repr(C)]
struct Shared {
    ring: [[u32; PIECE]; PIECES],
    links: [[u32; 3]; PIECES],
    frame: Option<Frame>,
    end: End,
}

struct Frame {
    stream: Stream,
    bytes: *const u8,
    pin: Pin,
    /// How many pieces the DMA has read.
    read: usize,
    started: u64,
}

struct Cell(UnsafeCell<Shared>);
// SAFETY: see `shared`.
unsafe impl Sync for Cell {}
static SHARED: Cell = Cell(UnsafeCell::new(Shared {
    ring: [[0; PIECE]; PIECES],
    links: [[0; 3]; PIECES],
    frame: None,
    end: End::Sent,
}));

/// # Safety
/// Only while nothing can interrupt that comes here too, or in the handler. There is one core.
#[inline(always)]
unsafe fn shared<'a>() -> &'a mut Shared {
    // SAFETY: promised by the caller.
    unsafe { &mut *SHARED.0.get() }
}

/// An output for bits. There is one.
#[derive(Debug)]
pub struct BitLine {
    pin: Pin,
}

impl BitLine {
    /// The pin is low from now on, and after a panic too.
    ///
    /// # Panics
    /// If the pin is only an input.
    pub fn new(pin: Pin) -> Self {
        pin.output_from(SIGNAL, false);
        pin.leave_peripheral();
        Self { pin }
    }

    /// Starts to send. `None` if something else has the I2S.
    ///
    /// # Safety
    /// The bytes have to be in RAM, as many as the stream was made for, and nobody may change them until the
    /// [`Sending`] is gone. That has to be dropped and not forgotten. [`on_interrupt`] has to be the handler
    /// of [`SOURCE`].
    pub unsafe fn start(&mut self, stream: Stream, bytes: *const u8) -> Option<Sending> {
        let claim = Claim::take(Peripheral::I2s1)?;
        // SAFETY: the claim makes the registers ours, and its reset has left them as after power-on. So
        // nothing interrupts yet, and nobody else uses what is shared. The handler gets it with the last
        // writes, when all is ready.
        unsafe {
            let Shared {
                ring,
                links,
                frame,
                end,
            } = shared();
            *end = End::Running;
            let frame = frame.insert(Frame {
                stream,
                bytes,
                pin: self.pin,
                read: 0,
                started: 0,
            });
            let first = links.as_ptr();
            for (n, piece) in ring.iter_mut().enumerate() {
                frame.fill(piece, n);
                let next = first.add((n + 1) % PIECES) as u32;
                links[n] = [ENTRY, piece.as_ptr() as u32, next];
            }
            // The clock first, which the resets may need.
            reg::write(CLOCK_CONF, CLOCK);
            reg::write(RATE_CONF, RATE);
            reg::write(CONF2, 0);
            reg::write(CONF_CHANNEL, 0);
            reg::write(CONF, ORDER | RESETS);
            reg::write(CONF, ORDER);
            reg::write(DMA_CONF, DMA_RESET);
            reg::write(DMA_CONF, 0);
            reg::write(FIFO_CONF, FIFO);
            reg::write(INT_CLEAR, u32::MAX);
            cpu::masked(|| {
                reg::write(INT_ENABLE, PIECE_READ);
                reg::write(OUT_LINK, first as u32 & ADDRESS as u32 | LINK_START);
                pause();
                frame.started = timer::now();
                reg::write(CONF, ORDER | START);
                // The stream begins with 30 us of low.
                pause();
                self.pin.follow(SIGNAL);
            });
        }
        Some(Sending { _claim: claim })
    }
}

/// 3 us, for the FIFO to fill before the start, and for the first low bits to come out after it.
fn pause() {
    let start = cpu::cycles();
    while cpu::cycles().wrapping_sub(start) < 3 * 240 {
        spin_loop();
    }
}

/// A frame on its way. Dropping it ends it, with the line low.
#[derive(Debug)]
pub struct Sending {
    /// Dropped after the code below, and then the I2S stands still and interrupts no more.
    _claim: Claim,
}

impl Sending {
    pub fn end(&self) -> End {
        // SAFETY: interrupts are masked.
        cpu::masked(|| unsafe { shared().end })
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        // SAFETY: interrupts are masked. Afterwards the handler finds no frame.
        cpu::masked(|| unsafe {
            if let Some(frame) = shared().frame.take() {
                frame.stop();
            }
        });
    }
}

impl Frame {
    /// # Safety
    /// As [`BitLine::start`] asks for.
    #[inline(always)]
    unsafe fn fill(&self, piece: &mut [u32; PIECE], number: usize) {
        for (place, word) in piece.iter_mut().enumerate() {
            // SAFETY: `word` asks only for bytes that the stream has. Volatile, because the DMA reads it.
            unsafe {
                let value = self.stream.word(number, place, |n| *self.bytes.add(n));
                (word as *mut u32).write_volatile(value);
            }
        }
    }

    /// The pin is low at once, and nothing interrupts any more.
    #[inline(always)]
    fn stop(&self) {
        self.pin.leave_peripheral();
        // SAFETY: the frame still has the claim.
        unsafe {
            reg::write(INT_ENABLE, 0);
            reg::write(CONF, ORDER);
        }
    }
}

/// Must be the handler of [`SOURCE`]. Returns whether the frame has ended. It is in RAM, and what it uses too,
/// so it also runs while flash is written.
#[unsafe(link_section = ".rwtext.auris.bits")]
pub fn on_interrupt() -> bool {
    // SAFETY: in the handler. The registers belong to the frame, and without one nothing interrupts.
    unsafe {
        reg::write(INT_CLEAR, PIECE_READ);
        let Shared {
            ring,
            links,
            frame,
            end,
        } = shared();
        let Some(running) = frame else {
            return false;
        };
        let last = reg::read(OUT_READ) as usize & ADDRESS;
        let link = |piece: usize| links.as_ptr().add(piece % PIECES) as usize & ADDRESS;
        // A piece can end between the two lines above. The call before has filled its place then, and nothing
        // is new, unless there was time to read the whole ring since.
        if last == link(running.read + PIECES - 1)
            && ((timer::now() - running.started) as u32) < due_us(running.read + PIECES)
        {
            return false;
        }
        // One interrupt can stand for several pieces.
        for _ in 0..PIECES {
            let place = running.read % PIECES;
            let next = running.read + PIECES;
            running.fill(ring.get_unchecked_mut(place), next);
            running.read += 1;
            *end = if (timer::now() - running.started) as u32 >= due_us(next) {
                End::Late
            } else if running.read >= running.stream.pieces() {
                End::Sent
            } else if link(place) == last {
                return false;
            } else {
                continue;
            };
            break;
        }
        if *end == End::Running {
            return false;
        }
        running.stop();
        *frame = None;
        true
    }
}
