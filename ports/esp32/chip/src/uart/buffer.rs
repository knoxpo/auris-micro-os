//! Received bytes on their way from the interrupt to a thread, and the places where some are
//! missing.
//!
//! Only the interrupt puts bytes in, and only one thread takes them out. The handler is in RAM, so
//! everything it uses here is inlined into it and cannot panic.

use core::sync::atomic::{
    AtomicU8, AtomicU32, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

use super::masked;

/// Bytes that wait for the program. A power of two, so that the counters may wrap.
pub const BUFFER: usize = 512;
/// Places with missing bytes that can wait at once. After one more, new bytes are dropped until the
/// program has seen the first.
pub(super) const GAPS: usize = 8;

/// What is missing at one place of the input. At least one of the numbers is not 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// Bytes that were dropped because the program did not take them in time.
    pub buffer_full: u32,
    /// How often the hardware ran full, because the interrupt came too late. Each time, some
    /// bytes in a row are missing, about 128 or more. Nobody knows how many.
    pub fifo_full: u32,
    /// Bytes that were dropped because one or more of them were damaged, for example by the wrong
    /// speed. The hardware does not say which, so up to 128 are dropped together.
    pub damaged: u32,
}

/// What [`Buffer::take`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Nothing,
    /// This many bytes, at least one. Nothing is missing between them or before them.
    Bytes(usize),
    /// Here, bytes are missing. The next call goes on behind them.
    Gap(Lost),
}

struct Gap {
    /// Before the byte with this number.
    at: AtomicUsize,
    buffer_full: AtomicU32,
    fifo_full: AtomicU32,
    damaged: AtomicU32,
}

pub(super) struct Buffer {
    bytes: [AtomicU8; BUFFER],
    /// How many bytes were stored and taken so far.
    stored: AtomicUsize,
    taken: AtomicUsize,
    gaps: [Gap; GAPS],
    /// How many gaps were noted and seen so far.
    noted: AtomicUsize,
    seen: AtomicUsize,
}

impl Buffer {
    pub const fn new() -> Self {
        Self {
            bytes: [const { AtomicU8::new(0) }; BUFFER],
            stored: AtomicUsize::new(0),
            taken: AtomicUsize::new(0),
            gaps: [const {
                Gap {
                    at: AtomicUsize::new(0),
                    buffer_full: AtomicU32::new(0),
                    fifo_full: AtomicU32::new(0),
                    damaged: AtomicU32::new(0),
                }
            }; GAPS],
            noted: AtomicUsize::new(0),
            seen: AtomicUsize::new(0),
        }
    }

    /// Forgets everything. The interrupt must be off.
    pub fn clear(&self) {
        self.taken.store(self.stored.load(Relaxed), Relaxed);
        self.seen.store(self.noted.load(Relaxed), Relaxed);
    }

    /// Only for the interrupt. If there is no room, the byte is dropped and counted.
    #[inline(always)]
    pub fn store(&self, byte: u8) {
        let stored = self.stored.load(Relaxed);
        let used = stored.wrapping_sub(self.taken.load(Acquire));
        // With no free place to note another gap, nothing may be stored behind the last one.
        if used >= BUFFER || self.open_gaps() >= GAPS {
            self.note(|gap| &gap.buffer_full, 1);
            return;
        }
        if let Some(place) = self.bytes.get(stored % BUFFER) {
            place.store(byte, Relaxed);
            self.stored.store(stored.wrapping_add(1), Release);
        }
    }

    /// Only for the interrupt: the hardware ran full.
    #[inline(always)]
    pub fn overflowed(&self) {
        self.note(|gap| &gap.fifo_full, 1);
    }

    /// Only for the interrupt: this many bytes were dropped, because one of them was damaged.
    #[inline(always)]
    pub fn damaged(&self, bytes: u32) {
        self.note(|gap| &gap.damaged, bytes);
    }

    #[inline(always)]
    fn open_gaps(&self) -> usize {
        let noted = self.noted.load(Relaxed);
        noted.wrapping_sub(self.seen.load(Acquire))
    }

    /// Adds to the gap behind the last stored byte.
    #[inline(always)]
    fn note(&self, kind: impl Fn(&Gap) -> &AtomicU32, count: u32) {
        let stored = self.stored.load(Relaxed);
        let noted = self.noted.load(Relaxed);
        if self.open_gaps() != 0
            && let Some(last) = self.gaps.get(noted.wrapping_sub(1) % GAPS)
            && last.at.load(Relaxed) == stored
        {
            let counter = kind(last);
            counter.store(counter.load(Relaxed).saturating_add(count), Relaxed);
        } else if let Some(gap) = self.gaps.get(noted % GAPS) {
            // It is free: `store` puts no byte behind the last gap while all are in use.
            gap.at.store(stored, Relaxed);
            gap.buffer_full.store(0, Relaxed);
            gap.fifo_full.store(0, Relaxed);
            gap.damaged.store(0, Relaxed);
            kind(gap).store(count, Relaxed);
            self.noted.store(noted.wrapping_add(1), Release);
        }
    }

    /// The oldest bytes, up to the next gap, or that gap. Only for one thread at a time.
    pub fn take(&self, out: &mut [u8]) -> Taken {
        let taken = self.taken.load(Relaxed);
        // In this order. A gap that comes after the first line is behind all bytes up to `stored`.
        let stored = self.stored.load(Acquire);
        let seen = self.seen.load(Relaxed);
        let gap = (self.noted.load(Acquire) != seen).then(|| &self.gaps[seen % GAPS]);
        let end = gap.map_or(stored, |gap| gap.at.load(Relaxed));
        let ready = end.wrapping_sub(taken);
        if ready == 0 {
            return gap.map_or(Taken::Nothing, |gap| {
                // The interrupt may still add to this one, so nothing may come in between.
                masked(|| {
                    self.seen.store(seen.wrapping_add(1), Release);
                    Taken::Gap(Lost {
                        buffer_full: gap.buffer_full.load(Relaxed),
                        fifo_full: gap.fifo_full.load(Relaxed),
                        damaged: gap.damaged.load(Relaxed),
                    })
                })
            });
        }
        let count = ready.min(out.len());
        for (n, byte) in out[..count].iter_mut().enumerate() {
            *byte = self.bytes[taken.wrapping_add(n) % BUFFER].load(Relaxed);
        }
        self.taken.store(taken.wrapping_add(count), Release);
        Taken::Bytes(count)
    }
}
