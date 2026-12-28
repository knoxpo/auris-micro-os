//! Where messages wait until they are sent.

use crate::{
    Frame,
    message::{HEAD, STATE, head},
};

/// The bytes that stand for a gap. It is for the sender alone and never goes out: how many bytes follow, as in
/// a message, and the whole number of the message behind it. No message is this short.
pub(crate) const GAP: usize = 5;

/// Messages in the order in which they were written, in `N` bytes. `N` is a power of two.
///
/// It does not lock anything. The port calls it with interrupts masked, from code in RAM, so everything
/// here is short and becomes part of the caller. Whatever a mistake elsewhere has written into it, no call
/// goes outside of it or takes for ever.
pub struct Buffer<const N: usize> {
    bytes: [u8; N],
    /// Where the oldest entry starts, and how many bytes are in use.
    start: usize,
    used: usize,
    /// The number of the next message.
    next: u32,
    /// The computer knows of every message below this number, also of those that were dropped.
    sent: u32,
    /// 1 if the last message was dropped. No `bool`, because damaged memory can hold any byte.
    gap: u8,
    /// 1 if a state has gone out since the start.
    told: u8,
}

/// What [`Buffer::read`] has found.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    /// The bytes of one entry. 0 if there is none, or no room for it.
    pub length: usize,
    /// The number of the next message that is written.
    pub next: u32,
    pub(crate) sent: u32,
    pub(crate) told: bool,
}

impl<const N: usize> Default for Buffer<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Buffer<N> {
    pub const fn new() -> Self {
        assert!(N.is_power_of_two());
        Self {
            bytes: [0; N],
            start: 0,
            used: 0,
            next: 0,
            sent: 0,
            gap: 0,
            told: 0,
        }
    }

    /// Adds a message. If there is no room for it, only its number is used up. The next one that has room
    /// notes that.
    #[inline(always)]
    pub fn put(&mut self, text: u16, time: u64, values: &[u8]) {
        let number = self.next;
        self.next = number.wrapping_add(1);
        let before = if self.gap == 0 { 0 } else { GAP };
        if before + HEAD + values.len() > N.saturating_sub(self.used) {
            self.gap = 1;
            return;
        }
        if before > 0 {
            let [a, b, c, d] = number.to_le_bytes();
            self.copy_in(&[GAP as u8 - 1, a, b, c, d]);
            self.gap = 0;
        }
        self.copy_in(&head(number as u16, text, time, values.len()));
        self.copy_in(values);
    }

    /// Copies the entry that starts so many bytes behind the oldest one to the start of `out`. It stays here,
    /// until [`sent`](Self::sent) removes it.
    #[inline(always)]
    pub fn read(&self, skip: usize, out: &mut [u8]) -> Found {
        let mut found = Found {
            length: 0,
            next: self.next,
            sent: self.sent,
            told: self.told != 0,
        };
        if skip >= self.used {
            return found;
        }
        let start = self.start.wrapping_add(skip) % N;
        let length = 1 + usize::from(self.bytes[start]);
        if let Some(out) = out.get_mut(..length) {
            let (one, two) = out.split_at_mut(length.min(N - start));
            one.copy_from_slice(&self.bytes[start..start + one.len()]);
            two.copy_from_slice(&self.bytes[..two.len()]);
            found.length = length;
        }
        found
    }

    /// Notes that this frame has gone out, and removes what was in it. If the same critical section sends
    /// it, then nothing is lost or sent twice, whenever a panic comes.
    #[inline(always)]
    pub fn sent(&mut self, frame: &Frame) {
        self.start = self.start.wrapping_add(frame.remove) % N;
        self.used = self.used.saturating_sub(frame.remove);
        self.sent = frame.sent;
        if frame.kind == STATE {
            self.told = 1;
        }
    }

    #[inline(always)]
    fn copy_in(&mut self, from: &[u8]) {
        let at = self.start.wrapping_add(self.used) % N;
        let (one, two) = from.split_at(from.len().min(N - at));
        self.bytes[at..at + one.len()].copy_from_slice(one);
        self.bytes[..two.len()].copy_from_slice(two);
        self.used += from.len();
    }
}
