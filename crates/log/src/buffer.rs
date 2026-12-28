//! Where messages wait until a thread sends them.

use crate::message::{HEAD, head};

/// Messages in the order in which they were written, in `N` bytes. `N` is a power of two.
///
/// It does not lock anything. The port calls it with interrupts masked, from code in RAM, so everything
/// here is short and becomes part of the caller.
pub struct Buffer<const N: usize> {
    bytes: [u8; N],
    /// Where the oldest message starts, and how many bytes are in use.
    start: usize,
    used: usize,
    /// The number of the next message.
    next: u32,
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
        }
    }

    /// Adds a message. If there is no room for it, only its number is used up, so that the gap shows.
    #[inline(always)]
    pub fn put(&mut self, text: u16, time: u64, values: &[u8]) {
        let number = self.next as u16;
        self.next = self.next.wrapping_add(1);
        if HEAD + values.len() <= N - self.used {
            self.copy_in(&head(number, text, time, values.len()));
            self.copy_in(values);
        }
    }

    /// Moves the oldest message to the start of `out`, and returns its length. 0 if there is none, or if
    /// `out` is too short for it.
    #[inline(always)]
    pub fn take(&mut self, out: &mut [u8]) -> usize {
        if self.used == 0 {
            return 0;
        }
        let length = 1 + usize::from(self.bytes[self.start % N]);
        let Some(out) = out.get_mut(..length) else {
            return 0;
        };
        let start = self.start % N;
        let (one, two) = out.split_at_mut(length.min(N - start));
        one.copy_from_slice(&self.bytes[start..start + one.len()]);
        two.copy_from_slice(&self.bytes[..two.len()]);
        self.start = (start + length) % N;
        self.used -= length;
        length
    }

    /// The number of the oldest message that is here. If there is none, that of the next one. So every
    /// message with a lower number was taken, or had no room.
    #[inline(always)]
    pub fn oldest(&self) -> u32 {
        if self.used == 0 {
            return self.next;
        }
        let at = |n: usize| self.bytes[(self.start + n) % N];
        let number = u16::from_le_bytes([at(1), at(2)]);
        // Fewer than 65,536 messages fit.
        let behind = (self.next as u16).wrapping_sub(number);
        self.next.wrapping_sub(behind.into())
    }

    #[inline(always)]
    fn copy_in(&mut self, from: &[u8]) {
        let at = (self.start + self.used) % N;
        let (one, two) = from.split_at(from.len().min(N - at));
        self.bytes[at..at + one.len()].copy_from_slice(one);
        self.bytes[..two.len()].copy_from_slice(two);
        self.used += from.len();
    }
}
