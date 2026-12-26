//! Memory with a fixed size for the closed library and for packets.
//!
//! The blocks lie one behind the other, each with a header. A search joins free neighbours on its
//! way and takes the first block that is large enough. A header that is not one of ours means
//! that somebody wrote past the end of a block, so that ends in a panic.

use core::ptr::NonNull;

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct Header {
    /// Of the whole block, a multiple of the header's size.
    size: u32,
    state: u32,
}
const HEADER: usize = size_of::<Header>();
const FREE: u32 = 0x6672_6565;
const USED: u32 = 0x7573_6564;

/// How full the heap is, in bytes and with the headers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapUse {
    pub size: usize,
    pub used: usize,
    /// The most that was ever in use.
    pub most: usize,
}

pub(crate) struct Heap {
    start: *mut u8,
    usage: HeapUse,
}
// SAFETY: the heap owns its memory, and every change needs `&mut`.
unsafe impl Send for Heap {}

impl Heap {
    /// A heap without memory, until [`give`](Self::give).
    pub const fn new() -> Self {
        Self {
            start: core::ptr::null_mut(),
            usage: HeapUse {
                size: 0,
                used: 0,
                most: 0,
            },
        }
    }

    /// # Safety
    /// The heap must get these `size` bytes for itself, for good. `start` must be a multiple of 8.
    pub unsafe fn give(&mut self, start: *mut u8, size: usize) {
        assert!(self.start.is_null(), "the heap already has memory");
        self.start = start;
        self.usage.size = size / HEADER * HEADER;
        self.write(0, self.usage.size, FREE);
    }

    pub fn usage(&self) -> HeapUse {
        self.usage
    }

    /// Returns `bytes` bytes at a multiple of 8, with any content.
    pub fn allocate(&mut self, bytes: usize) -> Option<NonNull<u8>> {
        // Larger ones would not fit anyway, and this keeps the next line from overflowing.
        if bytes > self.usage.size {
            return None;
        }
        let needed = HEADER + bytes.max(1).next_multiple_of(HEADER);
        let mut at = 0;
        while at < self.usage.size {
            let (mut size, state) = self.read(at);
            if state == FREE {
                while at + size < self.usage.size {
                    let (more, FREE) = self.read(at + size) else {
                        break;
                    };
                    size += more;
                }
                if size >= needed {
                    // A rest too small for a block of its own cannot be: it has room for a header.
                    if size > needed {
                        self.write(at + needed, size - needed, FREE);
                    }
                    self.write(at, needed, USED);
                    self.usage.used += needed;
                    self.usage.most = self.usage.most.max(self.usage.used);
                    // SAFETY: inside the memory of the heap.
                    return NonNull::new(unsafe { self.start.add(at + HEADER) });
                }
                self.write(at, size, FREE);
            }
            at += size;
        }
        None
    }

    /// Takes back what [`allocate`](Self::allocate) returned.
    ///
    /// # Panics
    /// If the block is not from this heap, or was already given back.
    pub fn free(&mut self, block: *mut u8) {
        let at = (block as usize)
            .checked_sub(self.start as usize + HEADER)
            .filter(|at| *at < self.usage.size && at.is_multiple_of(HEADER))
            .expect("this block is not from the radio's heap");
        let (size, state) = self.read(at);
        assert!(state == USED, "a block of the radio's heap was freed twice");
        self.write(at, size, FREE);
        self.usage.used -= size;
    }

    fn read(&self, at: usize) -> (usize, u32) {
        // SAFETY: `at` is a multiple of the header's size and below the size of the memory. Any
        // content is a valid header.
        let Header { size, state } = unsafe { self.start.add(at).cast::<Header>().read() };
        let size = size as usize;
        let ours = (state == FREE || state == USED)
            && size >= HEADER
            && size.is_multiple_of(HEADER)
            && size <= self.usage.size - at;
        assert!(ours, "the radio's heap is damaged at {at}");
        (size, state)
    }

    fn write(&mut self, at: usize, size: usize, state: u32) {
        let size = size as u32;
        // SAFETY: as in `read`.
        unsafe {
            self.start
                .add(at)
                .cast::<Header>()
                .write(Header { size, state })
        };
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::{boxed::Box, vec, vec::Vec};

    use super::*;

    fn heap(size: usize) -> Heap {
        let memory = Box::leak(vec![[0xAA_u8; 8]; size / 8].into_boxed_slice());
        // `[u8; 8]` alone has no alignment, so check it.
        let start = memory.as_mut_ptr().cast::<u8>();
        assert!((start as usize).is_multiple_of(8));
        let mut heap = Heap::new();
        // SAFETY: the memory is leaked, so it belongs to the heap for good.
        unsafe { heap.give(start, size) };
        heap
    }

    #[test]
    fn nothing_without_memory() {
        assert_eq!(Heap::new().allocate(1), None);
        assert_eq!(Heap::new().allocate(0), None);
    }

    #[test]
    fn uses_everything_and_joins_it_again() {
        let mut heap = heap(1024);
        let blocks: Vec<_> = core::iter::from_fn(|| heap.allocate(24)).collect();
        assert_eq!(blocks.len(), 1024 / 32);
        assert_eq!(heap.usage().used, 1024);
        for block in blocks
            .iter()
            .step_by(2)
            .chain(blocks.iter().skip(1).step_by(2))
        {
            heap.free(block.as_ptr());
        }
        assert_eq!(heap.usage().used, 0);
        assert_eq!(heap.usage().most, 1024);
        assert!(heap.allocate(1024 - HEADER + 1).is_none());
        assert!(heap.allocate(1024 - HEADER).is_some());
        assert!(heap.allocate(0).is_none());
        assert!(heap.allocate(usize::MAX).is_none());
    }

    /// Fills every block with its own number, so an overlap shows.
    #[test]
    fn random_use_never_overlaps() {
        let mut heap = heap(8192);
        let mut held: Vec<(NonNull<u8>, usize, u8)> = Vec::new();
        let mut random = 1u32;
        let mut refused = 0;
        for round in 0..20_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let choice = (random >> 16) as usize;
            if choice & 1 == 0 || held.is_empty() {
                let (size, mark) = (choice >> 1 & 0x1FF, round as u8);
                let Some(block) = heap.allocate(size) else {
                    refused += 1;
                    continue;
                };
                assert!((block.as_ptr() as usize).is_multiple_of(8));
                // SAFETY: the block has this size.
                unsafe { block.as_ptr().write_bytes(mark, size) };
                held.push((block, size, mark));
            } else {
                let (block, size, mark) = held.swap_remove(choice % held.len());
                // SAFETY: as above.
                let bytes = unsafe { core::slice::from_raw_parts(block.as_ptr(), size) };
                assert!(bytes.iter().all(|&byte| byte == mark));
                heap.free(block.as_ptr());
            }
        }
        assert!(refused > 0, "the heap was never full");
        held.iter()
            .for_each(|(block, ..)| heap.free(block.as_ptr()));
        assert_eq!(heap.usage().used, 0);
        assert!(heap.allocate(8192 - HEADER).is_some());
    }

    #[test]
    #[should_panic(expected = "freed twice")]
    fn notices_a_second_free() {
        let mut heap = heap(64);
        let block = heap.allocate(8).unwrap().as_ptr();
        heap.free(block);
        heap.free(block);
    }

    #[test]
    #[should_panic(expected = "not from the radio's heap")]
    fn notices_a_foreign_block() {
        let mut other = [0u64; 1];
        heap(64).free(other.as_mut_ptr().cast());
    }

    #[test]
    #[should_panic(expected = "damaged at 16")]
    fn notices_a_write_past_the_end() {
        let mut heap = heap(64);
        let block = heap.allocate(8).unwrap();
        // SAFETY: still inside the memory of the test.
        unsafe { block.as_ptr().add(8).write_bytes(0, 8) };
        heap.allocate(8);
    }
}
