//! Uses UART, SPI, PWM, pulse capture, 1-Wire and I2C at once on a bare board. **Nothing may be
//! connected to the pins in boards/unwired.toml**, because the test drives them.
//!
//! `scripts/run.sh io-test 120 "io tests done"`
//!
//! `uart-test`, `spi-test` and `pulse-test` look at each driver alone. This one asks whether they leave
//! each other alone: all blocks work at the same time, and meanwhile some of them are reset, stopped,
//! started or asked for twice. Outputs and inputs are joined inside the chip. On I2C, the chip pretends a
//! device with a memory, as `bus-test` does.
//!
//! It also prints how much of each stack was used, and what is left of the processor.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx,
    embedded_hal::i2c::I2c as _,
    println,
    wiring::{I2cDevice, OneWire, Parity, PulseInput, PwmOutput, SpiDevice, Uart},
};
use auris_chip_esp32::{
    cpu, i2c,
    interrupt::Source,
    peripheral::{Claim, Peripheral},
    pin::{self, Pin},
    pulse, reg, spi, timer,
    uart::{Config, Port},
};
use auris_kernel::{MAX_THREADS, flash_window, info};
use auris_kernel_esp32::{i2c::I2cBus, uart};
use auris_runtime_esp32::interrupt::{self, Level};

#[path = "../../bus-test/src/device.rs"]
mod device;
mod load;
mod memory;
use load::{Load, WITHOUT_ONE};

auris::board!();

const fn pin(number: u8) -> Pin {
    Pin::new(number).expect("is in the board file")
}
const UART_OUT: [Pin; 2] = [pin(17), pin(13)];
const MOSI: [Pin; 2] = [pin(23), pin(27)];
const SELECTS: [Pin; 2] = [pin(4), pin(32)];
const FAN: Pin = pin(25);
const BACKLIGHT: Pin = pin(5);
const CLOCK: Pin = pin(22);
const DATA: Pin = pin(33);

static UARTS: Load = Load::new("UART1 and UART2");
static SPI2: Load = Load::new("SPI2");
static SPI3: Load = Load::new("SPI3");
static WAVES: Load = Load::new("PWM and pulse capture");
static ONE_WIRES: [Load; 2] = [Load::new("1-Wire 0"), Load::new("1-Wire 1")];
static I2C: Load = Load::new("I2C");
static ALL: [&Load; 7] = [
    &UARTS,
    &SPI2,
    &SPI3,
    &WAVES,
    &ONE_WIRES[0],
    &ONE_WIRES[1],
    &I2C,
];

type Waves = (PwmOutput, PwmOutput, PulseInput, PulseInput);
static FOR_UARTS: Queue<(Uart, Uart), 1> = Queue::new();
static FOR_SPI2: Queue<SpiDevice, 1> = Queue::new();
static FOR_SPI3: Queue<SpiDevice, 1> = Queue::new();
static FOR_WAVES: Queue<Waves, 1> = Queue::new();
static FOR_ONE_WIRES: [Queue<OneWire, 1>; 2] = [const { Queue::new() }; 2];
static FOR_I2C: Queue<I2cDevice, 1> = Queue::new();

/// Waits for what the thread needs. The test has all of it at first.
fn get<T: Send>(cx: &ThreadCx, queue: &Queue<T, 1>) -> T {
    let value = queue.receive(cx, Deadline::NEVER);
    value.unwrap_or_else(|_| unreachable!("waits as long as it takes"))
}

#[auris::thread(priority = 5, stack = 4096)]
fn uarts(cx: ThreadCx) -> ! {
    let (one, two) = get(&cx, &FOR_UARTS);
    load::uarts(&cx, &UARTS, one, two, UART_OUT)
}

#[auris::thread(priority = 5, stack = 4096)]
fn spi2(cx: ThreadCx) -> ! {
    let device = get(&cx, &FOR_SPI2);
    load::spi(&cx, &SPI2, device, spi::Bus::Two, MOSI[0])
}

#[auris::thread(priority = 5, stack = 4096)]
fn spi3(cx: ThreadCx) -> ! {
    let device = get(&cx, &FOR_SPI3);
    load::spi(&cx, &SPI3, device, spi::Bus::Three, MOSI[1])
}

#[auris::thread(priority = 5, stack = 4096)]
fn waves(cx: ThreadCx) -> ! {
    let (fan, backlight, fan_signal, light_signal) = get(&cx, &FOR_WAVES);
    load::waves(&cx, &WAVES, fan, backlight, fan_signal, light_signal)
}

#[auris::thread(priority = 5, stack = 4096)]
fn one_wire0(cx: ThreadCx) -> ! {
    let bus = get(&cx, &FOR_ONE_WIRES[0]);
    load::one_wire(&cx, &ONE_WIRES[0], bus)
}

#[auris::thread(priority = 5, stack = 4096)]
fn one_wire1(cx: ThreadCx) -> ! {
    let bus = get(&cx, &FOR_ONE_WIRES[1]);
    load::one_wire(&cx, &ONE_WIRES[1], bus)
}

#[auris::thread(priority = 5, stack = 4096)]
fn i2c0(cx: ThreadCx) -> ! {
    let device = get(&cx, &FOR_I2C);
    memory::load(&cx, &I2C, device)
}

/// Counts while nobody else needs the processor.
static LEFT_OVER: AtomicU32 = AtomicU32::new(0);

static REST_STACK: Stack<1024> = Stack::new();
static REST: Thread = Thread::new("rest", Priority::new(1), &REST_STACK, rest);

fn rest(_: ThreadCx) -> ! {
    loop {
        LEFT_OVER.fetch_add(1, Relaxed);
    }
}

static STACK: Stack<8192> = Stack::new();
/// Above all others, and it mostly sleeps.
static TEST: Thread = Thread::new("test", Priority::new(10), &STACK, test);

auris::app!(
    TEST,
    uarts::THREAD,
    spi2::THREAD,
    spi3::THREAD,
    waves::THREAD,
    one_wire0::THREAD,
    one_wire1::THREAD,
    i2c0::THREAD,
    REST
);

static FAILED: AtomicU32 = AtomicU32::new(0);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

/// Lets these work for so long, and does something else again and again meanwhile. Returns whether
/// each had at least 20 rounds and none was wrong. Only SPI2 may be stuck, and exactly so many times.
/// A reset can also hit it while a finished transfer is read, so then as many may be wrong too.
fn run(
    cx: &ThreadCx,
    loads: &[&Load],
    ms: u64,
    stuck: u32,
    mut meanwhile: impl FnMut(&ThreadCx),
) -> bool {
    loads.iter().for_each(|load| load.start());
    let end = cx.now() + Duration::from_millis(ms);
    while cx.now() < end {
        meanwhile(cx);
    }
    loads.iter().for_each(|load| load.stop());
    let limit = cx.now() + Duration::from_millis(5000);
    while loads.iter().any(|load| load.is_busy()) && cx.now() < limit {
        cx.sleep(Duration::from_millis(1));
    }
    let mut right = true;
    for load in loads {
        let count = |counter: &AtomicU32| counter.load(Relaxed);
        let (rounds, wrong) = (count(&load.rounds), count(&load.wrong));
        let expected = if core::ptr::eq(*load, &SPI2) {
            stuck
        } else {
            0
        };
        let found = count(&load.stuck);
        println!(
            "  {}: {rounds} rounds, {wrong} wrong, {found} stuck",
            load.name
        );
        right &= !load.is_busy() && rounds >= 20 && wrong <= expected && found == expected;
    }
    right
}

fn nap(cx: &ThreadCx) {
    cx.sleep(Duration::from_millis(10));
}

/// What the lowest thread counts in this time while nobody works.
fn left_over(cx: &ThreadCx, ms: u64) -> u32 {
    let before = LEFT_OVER.load(Relaxed);
    cx.sleep(Duration::from_millis(ms));
    LEFT_OVER.load(Relaxed).wrapping_sub(before)
}

/// Whether somebody else gets any of the blocks, or the board.
fn is_refused(cx: &ThreadCx) -> bool {
    let blocks = [
        Peripheral::Uart1,
        Peripheral::Uart2,
        Peripheral::Spi2,
        Peripheral::Spi3,
        Peripheral::Ledc,
        Peripheral::Rmt,
    ];
    let config = const { Config::new(9600, Parity::None, 1) };
    // With other pins, and with another speed.
    let wire = i2c::Config::new(100_000);
    let controller = i2c::I2c::new(i2c::Bus::Zero, DATA, CLOCK, wire, i2c::Spin);
    const SHARED: I2cBus = I2cBus::new(i2c::Bus::Zero, CLOCK, DATA, i2c::Config::new(100_000));
    let shared = SHARED.in_thread(cx).write(device::ADDRESS, &[0]);
    blocks.into_iter().all(|block| Claim::take(block).is_none())
        && uart::Uart::new(Port::One, Some(UART_OUT[0]), None, config).is_none()
        && spi::Spi::new(spi::Bus::Two, pin(18), Some(MOSI[0]), None).is_none()
        && matches!(controller, Err(i2c::ConfigError::InUse))
        && shared == Err(i2c::Error::InUse)
        && board::Board::take().is_none()
}

/// Holds SPI2 in its reset, as if it hung. Its driver starts it again.
fn hang_spi2() {
    const RESETS: usize = 0x3FF0_00C4;
    let bit = 1 << Peripheral::Spi2.bit();
    // SAFETY: changes only the bit of this controller.
    cpu::masked(|| unsafe { reg::write(RESETS, reg::read(RESETS) | bit) });
}

fn test(cx: ThreadCx) -> ! {
    println!("\nio test");
    let board = board::Board::take().expect("only this thread takes the board");
    let is = |pins: &[Pin], high| pins.iter().all(|pin| pin.read() == high);
    // Longer than a pull needs to charge a pin.
    cx.sleep(Duration::from_millis(2));
    check(
        is(&SELECTS, true) && is(&UART_OUT, true) && is(&[FAN], false) && is(&[BACKLIGHT], true),
        "every output is off at first",
    );
    // Above everything else, because the pretended device has to answer in time.
    interrupt::connect(Source::PINS, Level::Three, memory::on_edge);
    pulse::hear(0, FAN);
    pulse::hear(1, BACKLIGHT);
    let waves = (
        board.fan,
        board.backlight,
        board.fan_signal,
        board.light_signal,
    );
    let sent = [
        FOR_UARTS
            .send(&cx, (board.uart1, board.uart2), Deadline::NOW)
            .is_ok(),
        FOR_SPI2.send(&cx, board.display, Deadline::NOW).is_ok(),
        FOR_SPI3.send(&cx, board.card, Deadline::NOW).is_ok(),
        FOR_WAVES.send(&cx, waves, Deadline::NOW).is_ok(),
        FOR_ONE_WIRES[0]
            .send(&cx, board.onewire0, Deadline::NOW)
            .is_ok(),
        FOR_ONE_WIRES[1]
            .send(&cx, board.onewire1, Deadline::NOW)
            .is_ok(),
        FOR_I2C.send(&cx, board.memory, Deadline::NOW).is_ok(),
    ];
    assert!(sent == [true; 7], "the queues are empty at first");
    // Each thread sets its blocks up.
    cx.sleep(Duration::from_millis(200));
    let idle = left_over(&cx, 1000);

    println!("each alone, for a second");
    let mut alone = true;
    for load in ALL {
        alone &= run(&cx, &[load], 1000, 0, nap);
    }
    check(alone, "each works alone");

    // The two share the RMT, and a fault between them came only every few seconds.
    println!("both 1-Wire buses, for 20 seconds");
    let both = run(&cx, &[&ONE_WIRES[0], &ONE_WIRES[1]], 20_000, 0, nap);
    check(both, "two threads with a 1-Wire bus each");

    println!("all at once, for 10 seconds");
    let before = LEFT_OVER.load(Relaxed);
    let right = run(&cx, &ALL, 10_000, 0, nap);
    let left = LEFT_OVER.load(Relaxed).wrapping_sub(before) / 10;
    println!(
        "  {} % of the processor were left",
        u64::from(left) * 100 / u64::from(idle.max(1))
    );
    check(right, "all work at once");

    println!("others ask for the same blocks meanwhile");
    let (mut asked, mut refused) = (0, 0);
    let right = run(&cx, &ALL, 3000, 0, |cx| {
        asked += 1;
        refused += u32::from(is_refused(cx));
        nap(cx);
    });
    println!("  {refused} of {asked} times refused");
    check(
        right && asked > 0 && refused == asked,
        "a second user is refused, and disturbs nobody",
    );

    println!("threads stand still for 5 ms again and again, as when flash is written");
    let right = run(&cx, &ALL, 5000, 0, |cx| {
        flash_window(cx, || {
            let end = timer::now() + 5000;
            while timer::now() < end {}
        });
        cx.sleep(Duration::from_millis(25));
    });
    check(right, "all go on around flash windows");

    println!("SPI2 hangs five times");
    let mut hangs = 0;
    let right = run(&cx, &ALL, 2500, 5, |cx| {
        if hangs < 5 {
            hangs += 1;
            hang_spi2();
        }
        cx.sleep(Duration::from_millis(300));
    });
    check(right, "a reset of SPI2 repairs it and disturbs nobody else");

    println!("UART1 starts and ends again and again");
    WITHOUT_ONE.store(true, Relaxed);
    // One round, in which the thread gives it up.
    let mut right = run(&cx, &[&UARTS], 500, 0, nap);
    let mut starts = 0;
    right &= run(&cx, &ALL, 5000, 0, |cx| {
        let config = const { Config::new(921_600, Parity::Odd, 2) };
        if let Some(mut one) = uart::Uart::new(Port::One, Some(UART_OUT[0]), None, config) {
            starts += 1;
            // Dropped in the middle of it.
            let _ = one.write(cx, &[0x55; 100], Deadline::NOW);
        }
        cx.sleep(Duration::from_millis(3));
    });
    println!("  {starts} starts");
    check(
        right && starts > 100,
        "starts and ends of UART1 disturb nobody, and not UART2 either",
    );

    // The first thing that a panic does. In a real one, no thread goes on after this.
    pin::outputs_off();
    let end = cx.now() + Duration::from_millis(3);
    let mut off = true;
    while cx.now() < end {
        off &= is(&SELECTS, true) && is(&UART_OUT, true);
        off &= is(&[FAN], false) && is(&[BACKLIGHT], true);
    }
    check(off, "a panic switches everything off");

    let mut enough = true;
    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "stack of {}: {} of {} bytes used",
            thread.name, thread.stack_used, thread.stack_size
        );
        enough &= thread.stack_size - thread.stack_used >= 256;
    }
    let handlers = interrupt::stack_unused();
    println!("stack of the handlers: {handlers} bytes were never used");
    check(enough && handlers >= 512, "every stack has room left");
    match FAILED.load(Relaxed) {
        0 => println!("io tests done, all passed"),
        failed => println!("io tests done, {failed} FAILED"),
    }
    cx.exit()
}
