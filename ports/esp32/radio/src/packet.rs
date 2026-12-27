//! Packets from the controller, in the heap until the host has read them.

use core::{
    ops::Deref,
    ptr::{NonNull, null_mut},
    slice,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::cpu;
use auris_kernel::Semaphore;

use crate::{link::Wake, report::is_advertising_report, services};

/// The start of a block, with the bytes of the packet behind it.
struct Block {
    next: *mut Block,
    length: usize,
}

/// One packet of the Bluetooth host interface. The first byte is its type.
pub struct Packet(NonNull<Block>);
// SAFETY: a packet owns its block.
unsafe impl Send for Packet {}

impl Deref for Packet {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        // SAFETY: `received` made the block with this many bytes behind it.
        unsafe {
            let block = self.0.as_ptr();
            slice::from_raw_parts(block.add(1).cast(), (*block).length)
        }
    }
}

impl Drop for Packet {
    fn drop(&mut self) {
        services::free(self.0.as_ptr().cast());
    }
}

/// How many packets wait. The list is only touched with interrupts masked.
pub static WAITING: Semaphore = Semaphore::new(0);
/// Async tasks that wait for one.
pub static ARRIVED: Wake = Wake::new();
static FIRST: AtomicPtr<Block> = AtomicPtr::new(null_mut());
static LAST: AtomicPtr<Block> = AtomicPtr::new(null_mut());

/// How many advertising reports may wait, at most about 9 KiB. Other devices decide how many
/// come, so they must not be able to fill the heap.
const MAX_REPORTS: u32 = 32;
static REPORTS: AtomicU32 = AtomicU32::new(0);
static DROPPED: AtomicU32 = AtomicU32::new(0);

/// How many advertising reports were dropped because the program read too slowly.
pub fn dropped_reports() -> u32 {
    DROPPED.load(Relaxed)
}

/// Copies a packet and puts it last. The library calls this from its thread or from a handler, so
/// it cannot wait for the host. Drops an advertising report if too many wait or the heap is full.
///
/// # Panics
/// If the heap is full, for any other packet. After losing one of those, the host and the
/// controller would no longer agree.
///
/// # Safety
/// `data` must point to `length` bytes.
pub unsafe extern "C" fn received(data: *const u8, length: u16) -> i32 {
    let length = length.into();
    // SAFETY: promised by the caller.
    let report = is_advertising_report(unsafe { slice::from_raw_parts(data, length) });
    let block = if report && REPORTS.load(Relaxed) >= MAX_REPORTS {
        None
    } else {
        services::allocate(size_of::<Block>() + length)
    };
    let Some(block) = block else {
        if report {
            DROPPED.fetch_add(1, Relaxed);
            return 0;
        }
        panic!(
            "no memory for a Bluetooth packet of {length} bytes, with {} packets unread: {:?}",
            unread(),
            services::heap_use()
        );
    };
    let block = block.cast::<Block>().as_ptr();
    // SAFETY: the block is new and large enough, and the caller promises the data. Whatever is in
    // the list was put there here and not taken out yet, and `mask` keeps others away from it.
    unsafe {
        let next = null_mut();
        block.write(Block { next, length });
        block
            .add(1)
            .cast::<u8>()
            .copy_from_nonoverlapping(data, length);
        REPORTS.fetch_add(report.into(), Relaxed);
        let state = cpu::mask();
        let last = LAST.load(Relaxed);
        if last.is_null() {
            FIRST.store(block, Relaxed);
        } else {
            (*last).next = block;
        }
        LAST.store(block, Relaxed);
        cpu::restore(state);
    }
    services::give(&WAITING);
    ARRIVED.wake();
    0
}

/// Takes the first packet. The caller must have a permit from [`WAITING`].
pub fn take() -> Packet {
    let state = cpu::mask();
    let first = NonNull::new(FIRST.load(Relaxed)).expect("`WAITING` has counted the packets");
    // SAFETY: as in `received`.
    unsafe {
        let next = first.as_ref().next;
        FIRST.store(next, Relaxed);
        if next.is_null() {
            LAST.store(next, Relaxed);
        }
        cpu::restore(state);
    }
    let packet = Packet(first);
    REPORTS.fetch_sub(is_advertising_report(&packet).into(), Relaxed);
    packet
}

fn unread() -> usize {
    let state = cpu::mask();
    let mut block = FIRST.load(Relaxed);
    let mut count = 0;
    // SAFETY: as in `received`.
    unsafe {
        while !block.is_null() {
            block = (*block).next;
            count += 1;
        }
        cpu::restore(state);
    }
    count
}
