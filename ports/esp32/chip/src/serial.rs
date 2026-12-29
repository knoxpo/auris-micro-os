//! Serial input on UART0, received by interrupt. Output is in `console`. The bootloader has no
//! interrupts and uses [`poll`].
//!
//! The hardware holds 128 bytes and the buffer here holds [`BUFFER`]. At 115200 baud a byte
//! takes 87 microseconds.

use core::sync::atomic::{
    AtomicU8, AtomicU32, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

use crate::{cpu, reg};

/// The way that reads work. `console` writes at the other address.
const FIFO: usize = 0x3FF4_0000;
const INT_RAW: usize = 0x3FF4_0004;
const INT_STATUS: usize = 0x3FF4_0008;
const INT_ENABLE: usize = 0x3FF4_000C;
const INT_CLEAR: usize = 0x3FF4_0010;
const STATUS: usize = 0x3FF4_001C;
const CONFIG1: usize = 0x3FF4_0024;
const FIFO_ADDRESSES: usize = 0x3FF4_0060;
const FIFO_SIZE: u32 = 128;

const FULL: u32 = 1 << 0;
const DAMAGED: u32 = 1 << 3;
const OVERFLOW: u32 = 1 << 4;
/// Nothing has come for a while, but there are bytes in the FIFO.
const PAUSE: u32 = 1 << 8;

/// Half of the FIFO, which leaves 5 ms to react.
const FULL_AT: u32 = FIFO_SIZE / 2;
/// In units of 8 bits.
const PAUSE_AFTER: u32 = 2;
const PAUSE_ENABLED: u32 = 1 << 31;

/// 89 ms of input at full speed. A power of two, so that the counters may wrap.
pub const BUFFER: usize = 1024;
static BYTES: [AtomicU8; BUFFER] = [const { AtomicU8::new(0) }; BUFFER];
/// How many bytes were stored and taken so far. Only the interrupt changes the first one.
static STORED: AtomicUsize = AtomicUsize::new(0);
static TAKEN: AtomicUsize = AtomicUsize::new(0);

static BUFFER_FULL: AtomicU32 = AtomicU32::new(0);
static FIFO_FULL: AtomicU32 = AtomicU32::new(0);
static FRAMES: AtomicU32 = AtomicU32::new(0);

/// What went wrong with the input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// Bytes that were dropped because the program did not take them in time.
    pub buffer_full: u32,
    /// How often the hardware ran full, because the interrupt came too late. Each time, some
    /// bytes in a row are missing, about 128 or more. Nobody knows how many.
    pub fifo_full: u32,
    /// How often a byte was damaged on the way, for example by the wrong speed.
    pub damaged: u32,
}

/// Throws away old input and starts receiving. `Source::SERIAL` must already lead to
/// [`on_interrupt`].
pub fn start() {
    #[cfg(feature = "second-core")]
    crate::second_core::only_core_0();
    // SAFETY: only this module uses the receiver of UART0.
    unsafe {
        reg::write(INT_ENABLE, 0);
        while waiting() != 0 {
            take_from_fifo();
        }
        let config = reg::read(CONFIG1) & !(0x7F << 24 | 0x7F);
        reg::write(
            CONFIG1,
            config | PAUSE_ENABLED | PAUSE_AFTER << 24 | FULL_AT,
        );
        reg::write(INT_CLEAR, FULL | PAUSE | OVERFLOW | DAMAGED);
        reg::write(INT_ENABLE, FULL | PAUSE | OVERFLOW | DAMAGED);
    }
}

/// Takes a byte straight from the hardware, if there is one. Only for a program that never calls
/// [`start`], such as the bootloader.
pub fn poll() -> Option<u8> {
    #[cfg(feature = "second-core")]
    crate::second_core::only_core_0();
    (waiting() != 0).then(take_from_fifo)
}

/// Takes the oldest byte, if there is one. Only one thread may call this.
pub fn read() -> Option<u8> {
    let taken = TAKEN.load(Relaxed);
    if taken == STORED.load(Acquire) {
        return None;
    }
    let byte = BYTES[taken % BUFFER].load(Relaxed);
    TAKEN.store(taken.wrapping_add(1), Release);
    Some(byte)
}

/// What was lost since the last call.
pub fn take_lost() -> Lost {
    Lost {
        buffer_full: BUFFER_FULL.swap(0, Relaxed),
        fifo_full: FIFO_FULL.swap(0, Relaxed),
        damaged: FRAMES.swap(0, Relaxed),
    }
}

/// The handler for `Source::SERIAL`. In RAM, so that input survives a flash write.
///
/// When the FIFO runs full, new bytes overwrite the oldest ones, and reading it gives the new
/// ones twice. So everything that is read after that is dropped, until the FIFO is empty.
#[unsafe(link_section = ".rwtext.auris.serial")]
pub fn on_interrupt() {
    // SAFETY: only this module uses the receiver of UART0. The FIFO is emptied before the
    // interrupt is cleared, or it would come again.
    unsafe {
        let why = reg::read(INT_STATUS);
        let mut overflowed = why & OVERFLOW != 0;
        while waiting() != 0 {
            let byte = take_from_fifo();
            if reg::read(INT_RAW) & OVERFLOW != 0 {
                overflowed = true;
                continue;
            }
            let stored = STORED.load(Relaxed);
            let used = stored.wrapping_sub(TAKEN.load(Acquire));
            match BYTES.get(stored % BUFFER) {
                Some(place) if used < BUFFER => {
                    place.store(byte, Relaxed);
                    STORED.store(stored.wrapping_add(1), Release);
                }
                _ => add_one(&BUFFER_FULL),
            }
        }
        reg::write(INT_CLEAR, if overflowed { why | OVERFLOW } else { why });
        if overflowed {
            add_one(&FIFO_FULL);
        }
        if why & DAMAGED != 0 {
            add_one(&FRAMES);
        }
    }
}

#[inline(always)]
fn add_one(counter: &AtomicU32) {
    counter.fetch_add(1, Relaxed);
}

/// Bytes in the FIFO. Its own counter can be wrong (chip fault 3.17), so this uses the addresses
/// that it reads and writes next.
#[inline(always)]
fn waiting() -> u32 {
    // SAFETY: reading these registers changes nothing.
    unsafe {
        let addresses = reg::read(FIFO_ADDRESSES);
        let (read, write) = (addresses >> 2 & 0x7FF, addresses >> 13 & 0x7FF);
        match write.wrapping_sub(read) % FIFO_SIZE {
            0 if reg::read(STATUS) & 0xFF != 0 => FIFO_SIZE,
            n => n,
        }
    }
}

/// An interrupt during this read can stop the bus for good (chip fault 3.21).
#[inline(always)]
fn take_from_fifo() -> u8 {
    // SAFETY: only this module takes bytes, and it checked that there is one.
    cpu::masked_whole(|| unsafe { reg::read(FIFO) } as u8)
}
