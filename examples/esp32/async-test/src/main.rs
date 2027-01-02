//! Tests the async layer on the chip: timers, wake-ups from an interrupt, sleeping while there is
//! nothing to do, and the Bluetooth host with its cryptography. The radio stays off, because the
//! host talks to a second one inside the chip. So this also runs in the emulator.
#![no_std]
#![no_main]

#[path = "../../../../crates/auris/tests/hosts/mod.rs"]
mod hosts;

use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    mem::MaybeUninit,
    ptr::null_mut,
    sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use auris::{
    MAX_THREADS, Spawner, ThreadCx,
    embassy_futures::join::join,
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    embassy_time::{Duration, Instant, Timer},
    info, println,
};
use auris_chip_esp32::{interrupt::Source, second_timer};
use auris_runtime_esp32::interrupt::{self, Level};

#[auris::main(priority = 10, stack = 36864, threads = [low])]
async fn main(_spawner: Spawner) {
    timers().await;
    interrupts().await;
    sleeping().await;

    let start = Instant::now();
    hosts::run().await;
    println!(
        "a device and two phones connected, and one paired twice, in {} ms, with {} bytes of memory",
        start.elapsed().as_millis(),
        MEMORY.used.load(Relaxed)
    );
    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "stack of {}: {} of {}",
            thread.name, thread.stack_used, thread.stack_size
        );
    }
    println!("async-test: ok");
}

/// Two tasks in one wait for different times.
async fn timers() {
    let worst = async |every| {
        let mut worst = 0;
        let mut next = Instant::now();
        for _ in 0..100 {
            next += Duration::from_micros(every);
            Timer::at(next).await;
            let now = Instant::now();
            assert!(now >= next, "too early");
            worst = worst.max((now - next).as_micros());
        }
        worst
    };
    let (a, b) = join(worst(3_000), worst(4_500)).await;
    println!("timers: at most {a} and {b} us late");
    assert!(a < 1_000 && b < 1_000);
}

static ALARM: Signal<CriticalSectionRawMutex, u64> = Signal::new();

fn on_alarm() {
    // Also ends the interrupt. The next alarm is far away.
    second_timer::set_alarm(u64::MAX);
    ALARM.signal(second_timer::now());
}

/// A handler wakes a task, as a driver would.
async fn interrupts() {
    second_timer::start();
    second_timer::set_alarm(u64::MAX);
    interrupt::connect(Source::SECOND_TIMER, Level::Three, on_alarm);
    let mut worst = 0;
    for _ in 0..100 {
        second_timer::set_alarm(second_timer::now() + 500);
        let handled = ALARM.wait().await;
        worst = worst.max(second_timer::now() - handled);
    }
    println!("interrupts: a task ran at most {worst} us after the handler woke it");
    assert!(worst < 1_000);
}

/// Counted by a less urgent thread, which only runs while the executor sleeps.
static TURNS: AtomicU32 = AtomicU32::new(0);

#[auris::thread(priority = 2, stack = 2048)]
fn low(cx: ThreadCx) -> ! {
    loop {
        let end = cx.now() + auris::Duration::from_millis(1);
        while cx.now() < end {}
        TURNS.fetch_add(1, Relaxed);
    }
}

async fn sleeping() {
    let before = TURNS.load(Relaxed);
    Timer::after_millis(100).await;
    let turns = TURNS.load(Relaxed) - before;
    println!("sleeping: a less urgent thread worked for {turns} of 100 ms");
    assert!((90..=100).contains(&turns));
}

/// Memory for the packets in the test of the hosts. Nothing is ever given back, which is enough
/// for that.
struct Memory {
    used: AtomicUsize,
}
#[global_allocator]
static MEMORY: Memory = Memory {
    used: AtomicUsize::new(0),
};

const SIZE: usize = 80 * 1024;
#[repr(align(16))]
struct Bytes(UnsafeCell<MaybeUninit<[u8; SIZE]>>);
// SAFETY: every block belongs to one caller.
unsafe impl Sync for Bytes {}
/// In the upper data RAM, which is never cleared. The radio would have a part of it, but stays off.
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
