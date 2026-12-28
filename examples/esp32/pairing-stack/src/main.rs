//! Measures how much stack a Bluetooth program needs, up to the end of pairing.
//!
//! The device is a program as in the documentation, alone in its thread. The phone is a second Bluetooth
//! host in a thread of its own. Both hosts and their cryptography are real, but there is no radio: the
//! packets go from one to the other in memory. So this also runs in the emulator. What the radio driver
//! needs of the stack is not in the number.
#![no_std]
#![no_main]

#[allow(dead_code, reason = "async-test uses the rest")]
#[path = "../../../../crates/auris/tests/hosts/mod.rs"]
mod hosts;

extern crate alloc;

use alloc::boxed::Box;
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    mem::MaybeUninit,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering::*},
};

use auris::{
    MAX_THREADS, ThreadCx,
    bluetooth::{self, Bluetooth, Device, Event},
    embassy_time::Instant,
    info, println,
};
use hosts::air::{Air, Controller};

#[bluetooth::device(name = "Auris")]
struct Test {
    clock: Clock,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Clock {
    #[value(uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify, paired)]
    seconds: u32,
}

/// Has to be larger than what the documentation says, so that a program that needs more is measured too.
const STACK: usize = 32768;

/// For the thread of the phone, once it is there.
static AIR: AtomicPtr<Air> = AtomicPtr::new(null_mut());

#[auris::main(priority = 10, stack = STACK, threads = [phone])]
fn main(cx: ThreadCx) -> ! {
    // `Air` is only made for one thread. Here a thread that is more urgent than the other uses it too. It
    // can interrupt the other one at any place, but always finishes first, as a call from there would. If
    // that happens while a list is in use, its `RefCell` panics.
    let air = Box::leak(Box::new(Air::default()));
    AIR.store(air, Release);
    let bluetooth = Bluetooth::new(Controller { air, me: 0 });
    auris::run_tasks(&cx, |spawner| spawner.spawn(test(bluetooth).unwrap()))
}

#[auris::task]
async fn test(bluetooth: Bluetooth<Controller<'static>>) {
    let ended = Test::run(bluetooth, serve).await;
    panic!("Bluetooth has stopped: {ended:?}");
}

async fn serve(device: &Device<'_, Test, Controller<'static>>) -> bluetooth::Error {
    device.allow_pairing_until(Instant::MAX);
    loop {
        let phone = match device.advertise().await {
            Ok(phone) => phone,
            Err(error) => return error,
        };
        print("connected");
        loop {
            match phone.next().await {
                Event::Paired => print("paired"),
                Event::PairingFailed => panic!("pairing failed"),
                Event::Disconnected(_) => break,
                _ => {}
            }
        }
    }
}

fn print(when: &str) {
    let threads = || (0..MAX_THREADS).filter_map(info);
    let main = threads().find(|thread| thread.name == "main").unwrap();
    println!("{when}: main has used {} bytes of stack", main.stack_used);
}

#[auris::thread(priority = 5, stack = 32768)]
fn phone(cx: ThreadCx) -> ! {
    // SAFETY: `main` is more urgent, so it has stored the address before this thread runs. See there.
    let air = unsafe { &*AIR.load(Acquire) };
    auris::run_tasks(&cx, |spawner| spawner.spawn(pair_twice(air).unwrap()))
}

#[auris::task]
async fn pair_twice(air: &'static Air) {
    hosts::with_client(air, 1, 2, async |_, connection| {
        assert!(hosts::pair(connection).await);
    })
    .await;
    println!("pairing-stack: ok");
}

/// Memory for the packets. Nothing is ever given back, which is enough for this.
struct Memory {
    used: AtomicUsize,
}
#[global_allocator]
static MEMORY: Memory = Memory {
    used: AtomicUsize::new(0),
};

const SIZE: usize = 32 * 1024;
#[repr(align(16))]
struct Bytes(UnsafeCell<MaybeUninit<[u8; SIZE]>>);
// SAFETY: every block belongs to one caller.
unsafe impl Sync for Bytes {}
/// In the upper data RAM, which the radio would have. It is never cleared.
#[unsafe(link_section = ".upper.bytes")]
static BYTES: Bytes = Bytes(UnsafeCell::new(MaybeUninit::uninit()));

// SAFETY: each block starts after the one before it, inside `BYTES`, at a multiple of 16.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size().next_multiple_of(16);
        let at = self.used.fetch_add(size, Relaxed);
        if layout.align() > 16 || at + size > SIZE {
            return null_mut();
        }
        // SAFETY: `at` is inside.
        unsafe { BYTES.0.get().cast::<u8>().add(at) }
    }
    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}
