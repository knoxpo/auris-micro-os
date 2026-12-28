//! Tests I2C and the ADC on a bare board, with nothing wired to pins 22, 27, 32 and 33:
//!
//! `scripts/run.sh bus-test 60 "bus tests done"`
//!
//! It erases 4 KiB of flash that is for tests: reserved in Micro, the first of the settings in Lite and Nano.
//!
//! The chip's own pulls play everything that is not there. With the pull-up, a line is free. With
//! the pull-down it stays low when the driver lets go, as if a device held it. `pretend.rs` makes
//! a whole device of that.
//!
//! This does not show that real devices, wires and resistors work, how exact the ADC is, or that
//! pins 36 and 39 stay quiet when the ADC starts.
#![no_std]
#![no_main]

use core::{
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{
    i2c::Bus,
    pin::{Input, Output, Pin, Pull},
    timer, watchdog,
};
use auris_kernel::{Priority, Stack, Thread, ThreadCx, start};
use auris_kernel_esp32::i2c;
use auris_runtime_esp32::println;
use embedded_hal::digital::{InputPin, OutputPin, StatefulOutputPin};

mod analog;
mod device;
mod lines;
mod pretend;
mod shared;
mod trace;
mod window;

auris_runtime_esp32::entry!(main);

/// One in each group of pins, because only one pin of a group can watch for edges.
const CLOCK: Pin = Pin::new(22).expect("exists");
const DATA: Pin = Pin::new(33).expect("exists");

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

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

static TEST_STACK: Stack<8192> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(10), &TEST_STACK, test);
/// Gets the bus as soon as it is free, also between two transfers of the test.
static PARTNER_STACK: Stack<4096> = Stack::new();
static PARTNER: Thread = Thread::new(
    "partner",
    Priority::new(11),
    &PARTNER_STACK,
    shared::partner,
);
static OTHER_STACK: Stack<2048> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(2), &OTHER_STACK, other);

/// Shows whether a thread of a lower priority gets the processor.
static OTHER_RUNS: AtomicU32 = AtomicU32::new(0);

fn other(_: ThreadCx) -> ! {
    loop {
        OTHER_RUNS.fetch_add(1, Relaxed);
    }
}

fn main() -> ! {
    // The bootloader's watchdog gives a program 9 seconds.
    watchdog::stop();
    println!("\nbus test");
    static THREADS: [&Thread; 3] = [&TEST, &PARTNER, &OTHER];
    start(&THREADS)
}

fn test(cx: ThreadCx) -> ! {
    i2c::connect(Bus::Zero);
    digital();
    lines::run();
    pretend::run(&cx);
    window::run(&cx);
    analog::run();
    trace::run();
    shared::run(&cx);
    match FAILED.load(Relaxed) {
        0 => println!("bus tests done, all passed"),
        failed => println!("bus tests done, {failed} FAILED"),
    }
    cx.exit()
}

/// The `embedded-hal` traits of plain pins.
fn digital() {
    let pin = Pin::new(27).expect("exists");
    let mut output = Output::new(pin, false);
    let mut right = output.is_set_low() == Ok(true) && !pin.read();
    right &= output.set_high().is_ok() && output.is_set_high() == Ok(true);
    wait_us(5);
    right &= pin.read();
    right &= output.toggle().is_ok() && output.is_set_low() == Ok(true);
    wait_us(5);
    right &= !pin.read();
    let mut input = Input::new(pin, Pull::Up);
    wait_us(50);
    right &= input.is_high() == Ok(true);
    let mut input = Input::new(pin, Pull::Down);
    wait_us(50);
    right &= input.is_low() == Ok(true);
    pin.input(Pull::None);
    check(right, "pins through the embedded-hal traits");
}
