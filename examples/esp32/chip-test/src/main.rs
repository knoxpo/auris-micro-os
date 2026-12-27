//! Tests the chip basics: clock, flash, timer, interrupts, thread switch, pins, factory data,
//! random numbers and serial input.
//!
//! `scripts/run.sh chip-test 30 "chip tests done"` runs what the board can do alone. That does not
//! show how fast the processor really is.
//! `HOST=chip_test.py scripts/run.sh chip-test 120` also sends serial input, and compares the
//! clock with this computer's for 120 seconds, three times.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_boot::Flash;
use auris_chip_esp32::{
    LAYOUT, SETTINGS, cpu, flash::RomFlash, interrupt::Source, reset, timer, watchdog,
};
use auris_runtime_esp32::{interrupt, interrupt::Level, println};

mod asm;
mod facts;
mod host;
mod pins;
mod switch;
mod tick;

auris_runtime_esp32::entry!(main);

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

fn main() -> ! {
    println!("chip test, reset reason: {:?}", reset::reason());
    clock();
    counter();
    interrupt::connect(Source::TIMER, Level::Two, tick::on_alarm);
    alarm();
    levels();
    flash();
    switch::run();
    pins::run();
    facts::run();
    // Until here, the bootloader's watchdog ends a test that hangs. The host takes longer.
    watchdog::stop();
    host::run();
    match FAILED.load(Relaxed) {
        0 => println!("chip tests done, all passed"),
        failed => println!("chip tests done, {failed} FAILED"),
    }
    loop {}
}

/// Both clocks come from the same PLL. So this finds a wrong divider, but only the host can tell
/// whether the PLL is right.
fn clock() {
    let from = (timer::now(), cpu::cycles());
    wait_us(100_000);
    let to = (timer::now(), cpu::cycles());
    let cycles = to.1.wrapping_sub(from.1);
    let per_second = u64::from(cycles) * 1_000_000 / (to.0 - from.0);
    println!("{per_second} cycles per second of the timer");
    check(
        per_second.abs_diff(240_000_000) < 24_000,
        "processor at 3 times the peripheral clock",
    );
}

fn counter() {
    let mut last = timer::now();
    let mut backwards = false;
    // SAFETY: nothing has a deadline yet.
    unsafe { timer::set(u64::from(u32::MAX) - 5_000) };
    let crossing = timer::now();
    for _ in 0..20_000 {
        let now = timer::now();
        backwards |= now < last && last < crossing - 1;
        last = now;
    }
    check(
        !backwards && last > u64::from(u32::MAX) && last < u64::from(u32::MAX) + 1_000_000,
        "timer counts on past 32 bits",
    );
}

fn alarm() {
    tick::start(0);
    let at = timer::now() + 10_000;
    tick::expect(at);
    wait_us(20_000);
    let (count, late) = tick::seen();
    println!("alarm came {late} us late");
    check(count == 1 && late < 20, "alarm at its time, once");

    let past = timer::now() - 5;
    tick::expect(past);
    wait_us(20);
    check(tick::seen().0 == 2, "alarm in the past comes at once");

    tick::expect(timer::now() + 1_000);
    timer::set_alarm(u64::MAX);
    wait_us(3_000);
    check(tick::seen().0 == 2, "alarm that was taken back never comes");

    // SAFETY: no alarm is set.
    unsafe { timer::set((2 << 32) - 1_000) };
    let at = timer::now() + 3_000;
    tick::expect(at);
    wait_us(6_000);
    let (count, late) = tick::seen();
    check(count == 3 && late < 20, "alarm beyond a 32-bit limit");
}

/// Each handler adds a digit: its level at the start, and 4 to 6 at the end.
static NOTES: AtomicU32 = AtomicU32::new(0);

fn note(digit: u32) {
    NOTES.store(NOTES.load(Relaxed) * 10 + digit, Relaxed);
}

fn levels() {
    fn one() {
        Source::SOFTWARE[1].clear();
        let first = NOTES.load(Relaxed) == 0;
        note(1);
        if first {
            Source::SOFTWARE[2].raise();
            cpu_wait();
            note(4);
        }
    }
    fn two() {
        Source::SOFTWARE[2].clear();
        note(2);
        Source::SOFTWARE[3].raise();
        cpu_wait();
        note(5);
    }
    fn three() {
        Source::SOFTWARE[3].clear();
        note(3);
        // Must wait until all the others are done.
        Source::SOFTWARE[1].raise();
        cpu_wait();
        note(6);
    }
    interrupt::connect(Source::SOFTWARE[1], Level::One, one);
    interrupt::connect(Source::SOFTWARE[2], Level::Two, two);
    interrupt::connect(Source::SOFTWARE[3], Level::Three, three);
    Source::SOFTWARE[1].raise();
    wait_us(100);
    let notes = NOTES.load(Relaxed);
    println!("order of the levels: {notes}");
    check(
        notes == 1_236_541,
        "higher levels interrupt lower ones, and no others",
    );
}

/// Longer than a request needs to arrive.
fn cpu_wait() {
    let from = cpu::cycles();
    while cpu::cycles().wrapping_sub(from) < 500 {}
}

/// Nothing keeps settings yet, so this is free, as in `kernel-test`.
const SCRATCH: u32 = SETTINGS.start;

fn sum(start: u32, bytes: impl Iterator<Item = u8>) -> u32 {
    bytes.fold(start, |sum, byte| {
        sum.rotate_left(5).wrapping_add(byte.into())
    })
}

/// Runs from flash on purpose: it may not run while flash is written.
static FROM_FLASH: AtomicU32 = AtomicU32::new(0);
fn in_flash() {
    Source::SOFTWARE[1].clear();
    FROM_FLASH.fetch_add(1, Relaxed);
}

fn flash() {
    // SAFETY: this program has one, the second core is stopped, and `hold_flash_handlers` keeps
    // handlers in flash waiting.
    let mut flash = unsafe { RomFlash::new() };
    let mut buffer = [0; 1024];
    // The first page of the program, which the bootloader maps for its constants.
    const PAGE: usize = 0x1_0000;
    let mapped = (0..PAGE).map(|at| {
        // SAFETY: the whole page is mapped.
        unsafe { (0x3F40_0000 as *const u8).add(at).read_volatile() }
    });
    let expected = sum(0, mapped);
    let mut direct = 0;
    let held = interrupt::hold_flash_handlers();
    for block in (0..PAGE).step_by(buffer.len()) {
        let _ = flash.read(LAYOUT.slots[0] + block as u32, &mut buffer);
        direct = sum(direct, buffer.iter().copied());
    }
    interrupt::release_flash_handlers(held);
    check(
        expected == direct,
        "flash reads the same through the cache and by command",
    );

    interrupt::connect(Source::SOFTWARE[1], Level::Three, in_flash);
    tick::start(1_000);
    let held = interrupt::hold_flash_handlers();
    Source::SOFTWARE[1].raise();
    let (before, from) = (tick::seen().0, timer::now());
    let erased = flash.erase_sector(SCRATCH);
    let took = timer::now() - from;
    let during = tick::seen().0 - before;
    let kept_waiting = FROM_FLASH.load(Relaxed) == 0;
    for (n, byte) in buffer.iter_mut().enumerate() {
        *byte = (n * 7 + n / 256) as u8;
    }
    let programmed = flash.program(SCRATCH, &buffer);
    let wanted = sum(0, buffer.iter().copied());
    buffer.fill(0);
    let read = flash.read(SCRATCH, &mut buffer);
    interrupt::release_flash_handlers(held);
    cpu_wait();
    tick::stop();
    println!("erase took {took} us, with {during} timer interrupts meanwhile");
    check(
        (erased, programmed, read) == (Ok(()), Ok(()), Ok(()))
            && sum(0, buffer.iter().copied()) == wanted,
        "flash erase, write and read",
    );
    check(
        took > 5_000 && u64::from(during) + 2 >= took / 1_000 && tick::largest_gap() < 1_100,
        "handler in RAM runs on time while the cache is off",
    );
    check(
        kept_waiting && FROM_FLASH.load(Relaxed) == 1,
        "handler in flash waits for the cache",
    );
}
