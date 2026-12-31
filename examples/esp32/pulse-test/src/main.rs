//! Tests PWM, pulse capture and 1-Wire on a bare board, with nothing wired to pins 13, 14, 18, 19, 21,
//! 22, 25, 26, 27 and 33:
//!
//! `scripts/run.sh pulse-test 60 "pulse tests done"`
//!
//! The input of a pin stays on while the pin is an output. So a pulse input measures what the PWM or a
//! thread does on the same pin, inside the chip. For 1-Wire, the pulls of the pin stand for the
//! line and for the devices on it.
//!
//! This does not show that real parts, wires and resistors work, or that the times are right against
//! another clock: both sides have the same crystal.
#![no_std]
#![no_main]

use core::{
    panic::PanicInfo,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{interrupt::Source, pin::Pin, timer, watchdog};
use auris_kernel::{Deadline, Duration, Priority, Stack, Thread, ThreadCx, start};
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

mod one_wire;
mod pulses;
mod pwm;

auris_runtime_esp32::entry!(main);

/// The PWM and the pulses.
const SIGNAL: Pin = Pin::new(22).expect("exists");
/// A second output, and a second 1-Wire bus.
const SECOND: Pin = Pin::new(27).expect("exists");
/// The 1-Wire bus. In the other group of pins, because only one of a group can watch for edges.
const LINE: Pin = Pin::new(33).expect("exists");

static FAILED: AtomicU32 = AtomicU32::new(0);

/// Notes and prints one result.
fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

fn wait_us(us: u64) {
    let end = timer::now() + us;
    while timer::now() < end {}
}

fn within(cx: &ThreadCx, ms: u64) -> Deadline {
    Deadline::at(cx.now() + Duration::from_millis(ms))
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

static TEST_STACK: Stack<8192> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(10), &TEST_STACK, test);
/// Makes pulses while the test sleeps. It could not if the test did not sleep.
static PLAYER_STACK: Stack<2048> = Stack::new();
static PLAYER: Thread = Thread::new("player", Priority::new(2), &PLAYER_STACK, pulses::player);
/// Counts while [`COUNTING`] and nobody else needs the processor.
static REST_STACK: Stack<1024> = Stack::new();
static REST: Thread = Thread::new("rest", Priority::new(1), &REST_STACK, rest);
static COUNTING: AtomicBool = AtomicBool::new(false);
static COUNTS: AtomicU32 = AtomicU32::new(0);

fn rest(cx: ThreadCx) -> ! {
    loop {
        if COUNTING.load(Relaxed) {
            COUNTS.fetch_add(1, Relaxed);
        } else {
            cx.sleep(Duration::from_millis(1));
        }
    }
}

/// How much the other thread counts in each millisecond that `work` takes.
fn others_count<R>(cx: &ThreadCx, work: impl FnOnce(&ThreadCx) -> R) -> (R, u64) {
    COUNTS.store(0, Relaxed);
    COUNTING.store(true, Relaxed);
    let start = cx.now();
    let result = work(cx);
    let us = (cx.now() - start).as_micros().max(1);
    COUNTING.store(false, Relaxed);
    (result, u64::from(COUNTS.load(Relaxed)) * 1000 / us)
}

fn main() -> ! {
    // The bootloader's watchdog gives a program 9 seconds.
    watchdog::stop();
    println!("\npulse test");
    static THREADS: [&Thread; 3] = [&TEST, &PLAYER, &REST];
    start(&THREADS)
}

fn test(cx: ThreadCx) -> ! {
    // Above everything else, because a pretended device has to answer within microseconds.
    interrupt::connect(Source::PINS, Level::Three, one_wire::on_edge);
    pwm::run(&cx);
    pulses::run(&cx);
    one_wire::two_buses(&cx);
    one_wire::run(&cx);
    match FAILED.load(Relaxed) {
        0 => println!("pulse tests done, all passed"),
        failed => println!("pulse tests done, {failed} FAILED"),
    }
    cx.exit()
}
