//! Tests SPI on a bare board. **Nothing may be connected to the pins in boards/unwired.toml**, because
//! the test drives them.
//!
//! `scripts/run.sh spi-test 30 "spi tests done"`
//!
//! Inside the chip, the input of each bus listens to the pin of its output, so everything that is sent
//! comes back. A thread that has nothing else to do looks at the pins from the side, and reads the slow
//! transfers as a device would.
//!
//! This does not show that a real part understands it, that long wires work, or how exact the clock
//! is, because everything here runs from one crystal.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx,
    embedded_hal::spi::{Operation, SpiDevice as _},
    println,
    wiring::{SpiDevice, SpiError},
};
use auris_chip_esp32::{
    cpu,
    pin::{self, Pin},
    reg,
    spi::Bus,
};

auris::board!();

static STACK: Stack<8192> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);

/// Has another device on the same bus. More urgent, so that it comes in between.
static PARTNER_STACK: Stack<4096> = Stack::new();
static PARTNER: Thread = Thread::new("partner", Priority::new(6), &PARTNER_STACK, partner);
static DEVICE: Queue<SpiDevice, 1> = Queue::new();
static ANSWERS: Queue<u32, 1> = Queue::new();

static WATCHER_STACK: Stack<2048> = Stack::new();
static WATCHER: Thread = Thread::new("watcher", Priority::new(2), &WATCHER_STACK, watcher);

auris::app!(TEST, PARTNER, WATCHER);

/// The levels of GPIO0 to 31.
const LEVELS: usize = 0x3FF4_403C;
const CLOCK: u8 = 18;
const MOSI: u8 = 23;
/// Of the devices on SPI2: four slow ones and four fast ones, each in the order of its mode.
const SELECTS: [u8; 8] = [4, 13, 14, 16, 17, 21, 22, 25];
const ALL_SELECTS: u32 = {
    let (mut all, mut n) = (0, 0);
    while n < SELECTS.len() {
        all |= 1 << SELECTS[n];
        n += 1;
    }
    all
};

/// How often the watcher has looked.
static LOOKS: AtomicU32 = AtomicU32::new(0);
/// How often it saw two devices selected at once.
static TWO_AT_ONCE: AtomicU32 = AtomicU32::new(0);
/// The chip select, as a bit, whose transfer it writes down, or 0.
static RECORD: AtomicU32 = AtomicU32::new(0);
/// Each change of clock (bit 1) and data (bit 0) while that is low.
static CHANGES: [AtomicU8; 128] = [const { AtomicU8::new(0) }; 128];
static CHANGE_COUNT: AtomicU32 = AtomicU32::new(0);
/// What the watcher does once, as soon as a device is selected.
static ORDER: AtomicU32 = AtomicU32::new(0);
/// Holds the controller in its reset.
const HANG: u32 = 1;
/// Switches the outputs off, as the first thing in a panic.
const PANIC: u32 = 2;
/// The levels right after that.
static AFTER_PANIC: AtomicU32 = AtomicU32::new(0);

fn watcher(_: ThreadCx) -> ! {
    loop {
        // SAFETY: reading the levels changes nothing.
        let levels = unsafe { reg::read(LEVELS) };
        let selected = !levels & ALL_SELECTS;
        if selected.count_ones() > 1 {
            TWO_AT_ONCE.fetch_add(1, Relaxed);
        }
        LOOKS.fetch_add(1, Relaxed);
        if selected == 0 {
            continue;
        }
        if selected == RECORD.load(Relaxed) {
            let now = (levels >> CLOCK & 1) << 1 | levels >> MOSI & 1;
            let count = CHANGE_COUNT.load(Relaxed) as usize;
            let new = count == 0 || u32::from(CHANGES[count - 1].load(Relaxed)) != now;
            if new && count < CHANGES.len() {
                CHANGES[count].store(now as u8, Relaxed);
                CHANGE_COUNT.store(count as u32 + 1, Relaxed);
            }
        }
        match ORDER.swap(0, Relaxed) {
            HANG => {
                const RESETS: usize = 0x3FF0_00C4;
                let bit = 1 << Bus::Two.peripheral().bit();
                // SAFETY: only this controller stops, and its driver starts it again.
                cpu::masked(|| unsafe { reg::write(RESETS, reg::read(RESETS) | bit) });
            }
            PANIC => {
                pin::outputs_off();
                // SAFETY: as above.
                AFTER_PANIC.store(unsafe { reg::read(LEVELS) }, Relaxed);
            }
            _ => {}
        }
    }
}

/// Reads the bytes from what the watcher saw, as a device in this mode does.
fn as_device<const N: usize>(mode: u8) -> Result<[u8; N], &'static str> {
    let count = (CHANGE_COUNT.load(Relaxed) as usize).min(CHANGES.len());
    let change = |n: usize| {
        let change = CHANGES[n].load(Relaxed);
        (change & 2 != 0, change & 1)
    };
    let idle = mode >= 2;
    if count == 0 || change(0).0 != idle || change(count - 1).0 != idle {
        return Err("the clock is not idle at the start and at the end");
    }
    let (mut bytes, mut bits, mut edges) = ([0; N], 0, 0);
    for n in 1..count {
        let ((clock_before, before), (clock, data)) = (change(n - 1), change(n));
        if clock == clock_before {
            continue;
        }
        edges += 1;
        let first = clock != idle;
        if first != (mode & 1 == 0) {
            continue;
        }
        if data != before {
            return Err("the data changed when a device reads it");
        }
        if let Some(byte) = bytes.get_mut(bits / 8) {
            *byte = *byte << 1 | data;
        }
        bits += 1;
    }
    if (bits, edges) == (8 * N, 16 * N) {
        Ok(bytes)
    } else {
        Err("wrong number of clocks")
    }
}

/// Sends three bytes, with a pause on both sides so that the watcher sees everything, and compares what
/// it saw. An interrupt can get in the way of the watcher, so there are three tries.
fn seen_from_outside(cx: &ThreadCx, device: &mut SpiDevice, select: u8, mode: u8) -> bool {
    const SENT: [u8; 3] = [0xA5, 0x0F, 0x31];
    for _ in 0..3 {
        CHANGE_COUNT.store(0, Relaxed);
        RECORD.store(1 << select, Relaxed);
        let result = device.in_thread(cx).transaction(&mut [
            Operation::DelayNs(200_000),
            Operation::Write(&SENT),
            Operation::DelayNs(200_000),
        ]);
        RECORD.store(0, Relaxed);
        // The watcher finishes what it was doing.
        cx.sleep(Duration::from_millis(1));
        let seen = as_device(mode);
        if result == Ok(()) && seen == Ok(SENT) {
            return true;
        }
        let count = CHANGE_COUNT.load(Relaxed);
        println!("mode {mode}: {result:?}, {seen:02x?}, {count} changes");
    }
    false
}

/// From now on, a bus hears itself. It has set up its pins at its first transfer.
fn join(bus: Bus, mosi: u8) {
    const SOURCES: usize = 0x3FF4_4130;
    const FROM_PIN: u32 = 1 << 7;
    let source = SOURCES + 4 * bus.signals().miso as usize;
    // SAFETY: only changes where this input comes from.
    unsafe { reg::write(source, FROM_PIN | u32::from(mosi)) };
}

const LONGEST: usize = 1000;

fn fill(bytes: &mut [u8], seed: u8) {
    for (n, byte) in bytes.iter_mut().enumerate() {
        *byte = (n as u8).wrapping_mul(37).wrapping_add(seed);
    }
}

/// Whether everything came back, and nothing else changed.
fn there_and_back(
    cx: &ThreadCx,
    device: &mut SpiDevice,
    count: usize,
    seed: u8,
) -> Result<bool, SpiError> {
    let (mut sent, mut got) = ([0; LONGEST], [0xEE; LONGEST]);
    fill(&mut sent, seed);
    let mut spi = device.in_thread(cx);
    spi.transfer(&mut got[..count], &sent[..count])?;
    let mut right = got[..count] == sent[..count] && got[count..].iter().all(|&b| b == 0xEE);
    spi.transfer_in_place(&mut got[..count])?;
    right &= got[..count] == sent[..count];
    Ok(right)
}

fn every_length(cx: &ThreadCx, device: &mut SpiDevice) -> bool {
    [0, 1, 63, 64, 65, LONGEST].iter().all(|&count| {
        let result = there_and_back(cx, device, count, count as u8);
        if result != Ok(true) {
            println!("{count} bytes: {result:?}");
        }
        result == Ok(true)
    })
}

const ROUNDS: u32 = 100;

fn rounds(cx: &ThreadCx, device: &mut SpiDevice, seed: u8) -> u32 {
    let results = (0..ROUNDS).map(|n| there_and_back(cx, device, 100, seed ^ n as u8));
    results.filter(|result| *result == Ok(true)).count() as u32
}

fn partner(cx: ThreadCx) -> ! {
    let device = DEVICE.receive(&cx, Deadline::NEVER);
    let right = device.map_or(0, |mut device| rounds(&cx, &mut device, 0x5A));
    let _ = ANSWERS.send(&cx, right, Deadline::NEVER);
    cx.exit()
}

fn level(number: u8) -> bool {
    Pin::new(number).expect("is in the board file").read()
}

/// How long it takes to send the longest transfer, in microseconds, and how often the watcher could
/// look meanwhile.
fn measure(cx: &ThreadCx, device: &mut SpiDevice) -> (u64, u32) {
    let bytes = [0; LONGEST];
    let (from, looks) = (cx.now(), LOOKS.load(Relaxed));
    let result = device.in_thread(cx).write(&bytes);
    let us = (cx.now() - from).as_micros();
    let looks = LOOKS.load(Relaxed).wrapping_sub(looks);
    (if result.is_ok() { us } else { 0 }, looks)
}

fn test(cx: ThreadCx) -> ! {
    let mut failed = 0;
    let mut check = |passed: bool, name: &str| {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        failed += u32::from(!passed);
    };
    println!("spi test");
    let mut board = board::Board::take().expect("only this thread takes the board");
    let nobody = || SELECTS.iter().all(|&pin| level(pin)) && level(32);
    check(nobody(), "no device is selected at first");

    let mut got = [0; 70];
    let result = board.slow0.in_thread(&cx).read(&mut got);
    check(
        result == Ok(()) && got == [0xFF; 70],
        "a missing device reads as 0xFF",
    );
    let result = board.other.in_thread(&cx).read(&mut got);
    check(
        result == Ok(()) && got == [0xFF; 70],
        "the same on the other bus",
    );
    join(Bus::Two, MOSI);
    join(Bus::Three, 27);

    for (device, select, mode) in [
        (&mut board.slow0, SELECTS[0], 0),
        (&mut board.slow1, SELECTS[1], 1),
        (&mut board.slow2, SELECTS[2], 2),
        (&mut board.slow3, SELECTS[3], 3),
    ] {
        println!("mode {mode} at 100 kHz");
        check(every_length(&cx, device), "0 to 1000 bytes come back");
        check(
            seen_from_outside(&cx, device, select, mode),
            "a device in this mode would read the same",
        );
    }
    for (device, mode) in [
        (&mut board.fast0, 0),
        (&mut board.fast1, 1),
        (&mut board.fast2, 2),
        (&mut board.fast3, 3),
    ] {
        println!("mode {mode} at 10 MHz");
        check(every_length(&cx, device), "0 to 1000 bytes come back");
    }
    check(
        every_length(&cx, &mut board.other),
        "0 to 1000 bytes come back on the other bus",
    );

    let looks = LOOKS.load(Relaxed);
    cx.sleep(Duration::from_millis(80));
    let idle = LOOKS.load(Relaxed).wrapping_sub(looks);
    let (slow, during) = measure(&cx, &mut board.slow0);
    let (fast, _) = measure(&cx, &mut board.fast0);
    println!("1000 bytes took {slow} us at 100 kHz and {fast} us at 10 MHz");
    check(
        (80_000..84_000).contains(&slow) && (800..2_000).contains(&fast),
        "the clock has the speed of the board file",
    );
    println!("the watcher looked {during} times meanwhile, and {idle} times in 80 ms of nothing");
    check(during > idle / 10 * 9, "others run during a long transfer");

    let sent = DEVICE.send(&cx, board.fast2, Deadline::NOW).is_ok();
    let mine = rounds(&cx, &mut board.slow1, 0xC3);
    let end = Deadline::at(cx.now() + Duration::from_millis(10_000));
    let others = ANSWERS.receive(&cx, end);
    println!("{mine} and {others:?} of {ROUNDS} rounds right");
    check(
        sent && mine == ROUNDS && others == Ok(ROUNDS),
        "two threads with two devices on one bus",
    );
    check(
        TWO_AT_ONCE.load(Relaxed) == 0 && LOOKS.load(Relaxed) > 1000,
        "never two devices selected at once",
    );

    ORDER.store(HANG, Relaxed);
    let from = cx.now();
    let result = board.slow0.in_thread(&cx).write(&[0; 64]);
    let us = (cx.now() - from).as_micros();
    println!("a controller that hangs: {result:?} after {us} us");
    // Twice the time of 64 bytes, and 1 ms.
    check(
        result == Err(SpiError::Stuck) && (11_240..13_000).contains(&us) && nobody(),
        "a controller that hangs is an error in time",
    );
    check(
        every_length(&cx, &mut board.slow0),
        "and works again after that",
    );

    drop(board.fast0);
    cx.sleep(Duration::from_millis(1));
    check(nobody(), "a device that nobody has is not selected");

    // In the middle of the 5 ms that the device would be selected.
    ORDER.store(PANIC, Relaxed);
    let result = board.slow3.in_thread(&cx).write(&[0; 64]);
    let after = AFTER_PANIC.load(Relaxed);
    println!("the levels after a panic: {after:#010x}, {result:?}");
    check(
        after & ALL_SELECTS == ALL_SELECTS && nobody(),
        "a panic in a transfer selects nobody",
    );
    match failed {
        0 => println!("spi tests done, all passed"),
        _ => println!("spi tests done, {failed} FAILED"),
    }
    cx.exit()
}
