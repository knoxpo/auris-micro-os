//! Memory for the packets, and a flash that is only in RAM.

use core::{
    alloc::{GlobalAlloc, Layout as Block},
    cell::UnsafeCell,
    mem::MaybeUninit,
    ops::Range,
    ptr::null_mut,
};

use auris_boot::{Flash, Region};
use auris_storage::Layout;

const SECTOR: u32 = 1024;
const SIZE: usize = 8 * SECTOR as usize;
/// In the upper data RAM, which nothing fills at the start.
#[unsafe(link_section = ".upper.flash")]
static mut FLASH: [u8; SIZE] = [0; SIZE];
pub const LAYOUT: Layout = Layout::new(
    Region {
        start: 0,
        end: SIZE as u32,
    },
    SECTOR,
);

/// Where the flash is, with all secrets that a device stores.
pub fn place() -> Range<usize> {
    let start = &raw const FLASH as usize;
    start..start + SIZE
}

/// As a real flash: writing only clears bits.
pub struct Simulated;

impl Simulated {
    pub fn empty() -> Self {
        // SAFETY: only one thread uses it, and makes only one of these.
        unsafe { (&raw mut FLASH).write_bytes(0xFF, 1) };
        Self
    }
}

impl Flash for Simulated {
    type Error = ();
    fn read(&mut self, offset: u32, to: &mut [u8]) -> Result<(), ()> {
        // SAFETY: only one thread uses it, and `Storage` stays inside its region.
        let flash = unsafe { &*(&raw const FLASH) };
        to.copy_from_slice(&flash[offset as usize..][..to.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
        // SAFETY: as above.
        let flash = unsafe { &mut *(&raw mut FLASH) };
        let to = flash[offset as usize..].iter_mut();
        to.zip(data).for_each(|(to, from)| *to &= from);
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
        // SAFETY: as above.
        let flash = unsafe { &mut *(&raw mut FLASH) };
        flash[offset as usize..][..SECTOR as usize].fill(0xFF);
        Ok(())
    }
}

/// Blocks of a few sizes. A free one starts with the address of the next one. Two threads use this, so each change is
/// one critical section.
struct Memory(UnsafeCell<Lists>);
struct Lists {
    /// How far the blocks reach that were ever given out.
    used: usize,
    /// The bytes of the blocks that are given out now.
    in_use: usize,
    free: [*mut u8; CLASSES],
}
/// From 32 bytes to 8 KiB, each twice as large as the one before.
const CLASSES: usize = 9;
// SAFETY: only used in critical sections.
unsafe impl Sync for Memory {}
#[global_allocator]
static MEMORY: Memory = Memory(UnsafeCell::new(Lists {
    used: 0,
    in_use: 0,
    free: [null_mut(); CLASSES],
}));

const ROOM: usize = 64 * 1024;
#[repr(align(32))]
struct Bytes(UnsafeCell<MaybeUninit<[u8; ROOM]>>);
// SAFETY: every block belongs to one caller.
unsafe impl Sync for Bytes {}
/// In the upper data RAM, which the radio would have. It is never cleared at the start.
#[unsafe(link_section = ".upper.bytes")]
static BYTES: Bytes = Bytes(UnsafeCell::new(MaybeUninit::uninit()));

/// The bytes in use now, and how far the memory was ever used.
pub fn heap() -> (usize, usize) {
    critical_section::with(|_| {
        // SAFETY: nobody else is here.
        let lists = unsafe { &*MEMORY.0.get() };
        (lists.in_use, lists.used)
    })
}

fn class(block: Block) -> usize {
    let size = block.size().max(block.align()).max(32).next_power_of_two();
    size.trailing_zeros() as usize - 5
}

// SAFETY: each block is inside `BYTES`, has one owner, and starts at a multiple of 32.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, block: Block) -> *mut u8 {
        let class = class(block);
        if class >= CLASSES || block.align() > 32 {
            return null_mut();
        }
        critical_section::with(|_| {
            // SAFETY: nobody else is here.
            let lists = unsafe { &mut *self.0.get() };
            let first = lists.free[class];
            if !first.is_null() {
                lists.in_use += 32 << class;
                // SAFETY: a free block starts with the address of the next one.
                lists.free[class] = unsafe { first.cast::<*mut u8>().read() };
                return first;
            }
            let at = lists.used;
            if at + (32 << class) > ROOM {
                return null_mut();
            }
            lists.used += 32 << class;
            lists.in_use += 32 << class;
            // SAFETY: `at` is inside.
            unsafe { BYTES.0.get().cast::<u8>().add(at) }
        })
    }
    unsafe fn dealloc(&self, at: *mut u8, block: Block) {
        critical_section::with(|_| {
            // SAFETY: as above.
            let lists = unsafe { &mut *self.0.get() };
            let class = class(block);
            lists.in_use -= 32 << class;
            let first = &mut lists.free[class];
            // SAFETY: the block is free, and has at least 32 bytes.
            unsafe { at.cast::<*mut u8>().write(*first) };
            *first = at;
        });
    }
}
