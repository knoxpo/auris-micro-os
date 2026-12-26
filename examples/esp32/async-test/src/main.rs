//! Tests the async layer on the chip: timers, wake-ups from an interrupt, sleeping while there is
//! nothing to do, and the Bluetooth host with its cryptography. The radio stays off, because the
//! host talks to a second one inside the chip. So this also runs in the emulator.
#![no_std]
#![no_main]

#[path = "../../../../crates/bluetooth/tests/two_hosts/mod.rs"]
mod two_hosts;

use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    mem::MaybeUninit,
    ptr::null_mut,
    sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use auris::{MAX_THREADS, Priority, Stack, Thread, ThreadCx, info, println};
use auris_chip_esp32::{interrupt::Source, second_timer};
use auris_runtime_esp32::interrupt::{self, Level};
use embassy_futures::join::join;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};

static STACK: Stack<16384> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(10), &STACK, main);
static LOW_STACK: Stack<2048> = Stack::new();
static LOW: Thread = Thread::new("low", Priority::new(2), &LOW_STACK, low);
auris::app!(MAIN, LOW);

fn main(cx: ThreadCx) -> ! {
    auris_async::run(&cx, |spawner| spawner.spawn(test().unwrap()))
}

#[embassy_executor::task]
async fn test() {
    timers().await;
    interrupts().await;
    sleeping().await;

    let start = Instant::now();
    two_hosts::run().await;
    println!(
        "two hosts connected and paired twice in {} ms, with {} bytes of memory",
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
#[repr(C, align(8))]
struct Memory {
    bytes: UnsafeCell<MaybeUninit<[u8; Memory::SIZE]>>,
    used: AtomicUsize,
}
#[global_allocator]
static MEMORY: Memory = Memory {
    bytes: UnsafeCell::new(MaybeUninit::uninit()),
    used: AtomicUsize::new(0),
};
// SAFETY: every block belongs to one caller.
unsafe impl Sync for Memory {}

impl Memory {
    const SIZE: usize = 48 * 1024;
}

// SAFETY: each block starts after the one before it, inside `bytes`, at a multiple of 8.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size().next_multiple_of(8);
        let at = self.used.fetch_add(size, Relaxed);
        if layout.align() > 8 || at + size > Self::SIZE {
            return null_mut();
        }
        // SAFETY: `at` is inside.
        unsafe { self.bytes.get().cast::<u8>().add(at) }
    }
    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}
