//! UART, SPI, 1-Wire and pulse capture beside the radio, on a bare board. **Nothing may be connected to
//! the pins in boards/unwired.toml**, because the test drives them.
//!
//! `scripts/run.sh radio-io-test 480 "radio io tests done"`
//!
//! The drivers and the radio both mask interrupts for a moment now and then. So this asks two things:
//! whether every byte and every length is still right while the radio works, and what the radio loses.
//! For the second one, the radio first advertises and then listens, with quiet and busy times in turn.
//! The radio's own library calls some functions for each packet, and their number shows if it did less.
//!
//! What is heard depends on the devices around the board, and nobody checks here that others hear the
//! board.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx,
    embedded_hal::pwm::SetDutyCycle,
    println,
    wiring::{OneWire, PulseInput, PwmOutput, SpiDevice, Uart, Wave},
};
use auris_chip_esp32::{flash::RomFlash, pin::Pin, pulse, spi};
use auris_kernel::{MAX_THREADS, info};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_radio_esp32::{Radio, callbacks, dropped_reports};

#[path = "../../io-test/src/load.rs"]
#[allow(dead_code, reason = "io-test needs all of it")]
mod load;
use load::{Load, within};

auris::board!();

const fn pin(number: u8) -> Pin {
    Pin::new(number).expect("is in the board file")
}
const UART_OUT: [Pin; 2] = [pin(17), pin(13)];
const MOSI: Pin = pin(23);
const FAST: Pin = pin(25);
const SLOW: Pin = pin(26);

static UARTS: Load = Load::new("UART1 and UART2");
static SPI2: Load = Load::new("SPI2");
static SHORT: Load = Load::new("pulses of 10 and 30 us");
static LONG: Load = Load::new("pulses of 98 and 2 ms");
static ONE_WIRES: [Load; 2] = [Load::new("1-Wire 0"), Load::new("1-Wire 1")];
static ALL: [&Load; 6] = [&UARTS, &SPI2, &SHORT, &LONG, &ONE_WIRES[0], &ONE_WIRES[1]];

static FOR_UARTS: Queue<(Uart, Uart), 1> = Queue::new();
static FOR_SPI2: Queue<SpiDevice, 1> = Queue::new();
static FOR_PULSES: [Queue<(PwmOutput, PulseInput), 1>; 2] = [const { Queue::new() }; 2];
static FOR_ONE_WIRES: [Queue<OneWire, 1>; 2] = [const { Queue::new() }; 2];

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
    load::spi(&cx, &SPI2, device, spi::Bus::Two, MOSI)
}

#[auris::thread(priority = 5, stack = 4096)]
fn short(cx: ThreadCx) -> ! {
    let (output, input) = get(&cx, &FOR_PULSES[0]);
    pulses(&cx, &SHORT, output, input, 40_000, 25, 100)
}

#[auris::thread(priority = 5, stack = 4096)]
fn long(cx: ThreadCx) -> ! {
    let (output, input) = get(&cx, &FOR_PULSES[1]);
    pulses(&cx, &LONG, output, input, 100_000_000, 98, 98_000)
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

/// The largest difference so far, in nanoseconds: of the short pulses, and of the long ones.
static WORST: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// PWM makes the pulses, so nothing that the processor does can change them. Both levels have to be right
/// to one step of the input, and 26 ns for the clocks of the two blocks.
fn pulses(
    cx: &ThreadCx,
    load: &Load,
    mut output: PwmOutput,
    mut input: PulseInput,
    period_ns: u32,
    percent: u8,
    longest_us: u32,
) -> ! {
    let Ok(()) = output.set_duty_cycle_percent(percent);
    // The first period with the new duty.
    cx.sleep(Duration::from_millis(250));
    let steps = u64::from(output.max_duty_cycle());
    let high = steps * u64::from(percent) / 100 * u64::from(period_ns) / steps;
    let high = high as u32;
    let most = (longest_us * 1000).div_ceil(32_767) + 26;
    let worst = &WORST[usize::from(longest_us > 1000)];
    load.work(cx, || {
        let wave = input.measure(cx, within(cx, 1500));
        // Otherwise the short ones would take half of the processor.
        cx.sleep(Duration::from_millis(2));
        let Ok(Wave {
            high_ns, low_ns, ..
        }) = wave
        else {
            println!("{wave:?}");
            return false.into();
        };
        let off = high_ns
            .abs_diff(high)
            .max(low_ns.abs_diff(period_ns - high));
        worst.fetch_max(off, Relaxed);
        (off <= most).into()
    })
}

static STACK: Stack<8192> = Stack::new();
/// Above the others, so that it takes what the radio has heard.
static TEST: Thread = Thread::new("test", Priority::new(10), &STACK, test);

auris::app!(
    TEST,
    uarts::THREAD,
    spi2::THREAD,
    short::THREAD,
    long::THREAD,
    one_wire0::THREAD,
    one_wire1::THREAD,
);

static FAILED: AtomicU32 = AtomicU32::new(0);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

const RESET: u16 = 0x0C03;
const SET_EVENT_MASK: u16 = 0x0C01;
const SET_ADVERTISING: u16 = 0x2006;
const SET_ADVERTISING_DATA: u16 = 0x2008;
const ENABLE_ADVERTISING: u16 = 0x200A;
const SET_SCAN: u16 = 0x200B;
const ENABLE_SCAN: u16 = 0x200C;

const COMMAND: u8 = 1;
const EVENT: u8 = 4;
const COMMAND_COMPLETE: u8 = 0x0E;
const LE_EVENT: u8 = 0x3E;

/// Sends a command and waits for its answer.
fn command(cx: &ThreadCx, radio: &Radio, code: u16, values: &[u8]) {
    let limit = within(cx, 1000);
    let mut packet = [0; 64];
    let [low, high] = code.to_le_bytes();
    packet[..4].copy_from_slice(&[COMMAND, low, high, values.len() as u8]);
    packet[4..][..values.len()].copy_from_slice(values);
    if let Err(error) = radio.send(cx, &packet[..4 + values.len()], limit) {
        panic!("command {code:#06x} was not sent: {error:?}");
    }
    loop {
        let Ok(answer) = radio.receive(cx, limit) else {
            panic!("no answer to command {code:#06x}");
        };
        if let [EVENT, COMMAND_COMPLETE, _, _, l, h, status, ..] = &*answer
            && [*l, *h] == [low, high]
        {
            assert!(*status == 0, "command {code:#06x} failed: {status:#04x}");
            return;
        }
    }
}

/// Every 20 ms on all three channels, which is as often as the standard allows.
fn advertise(cx: &ThreadCx, radio: &Radio, on: bool) {
    if on {
        let interval = 32_u16.to_le_bytes();
        let mut values = [0; 15];
        values[..2].copy_from_slice(&interval);
        values[2..4].copy_from_slice(&interval);
        values[13] = 7;
        command(cx, radio, SET_ADVERTISING, &values);
        let data = b"\x0A\x02\x01\x04\x06\x09Auris";
        let mut values = [0; 32];
        values[..data.len()].copy_from_slice(data);
        command(cx, radio, SET_ADVERTISING_DATA, &values);
    }
    command(cx, radio, ENABLE_ADVERTISING, &[u8::from(on)]);
}

/// Listens all the time, and reports each packet.
fn listen(cx: &ThreadCx, radio: &Radio, on: bool) {
    if on {
        command(cx, radio, SET_SCAN, &[0, 32, 0, 32, 0, 0, 0]);
    }
    command(cx, radio, ENABLE_SCAN, &[u8::from(on), 0]);
}

/// Callbacks that say how much the radio did.
const WORK: [&str; 4] = [
    "coex_bt_request",
    "coex_bb_reset_lock",
    "queue_send_from_isr",
    "rand",
];
fn work_done() -> [u32; WORK.len()] {
    WORK.map(|name| {
        let calls = callbacks().find(|(other, _)| *other == name);
        calls.expect("is a callback").1
    })
}

const TIME_MS: u64 = 5000;

/// Quiet and busy times in turn. Returns what the radio did in all quiet times, and in all busy ones, and
/// how many reports of others came. That number changes by itself, so listening needs more times.
fn in_turn(cx: &ThreadCx, radio: &Radio, times: usize) -> [([u32; WORK.len()], u32); 2] {
    let mut all = [([0; WORK.len()], 0); 2];
    for time in 0..2 * times {
        let busy = time % 2 == 1;
        if busy {
            ALL.iter().for_each(|load| load.go_on());
        }
        let (done, heard) = &mut all[usize::from(busy)];
        let before = work_done();
        let end = within(cx, TIME_MS);
        let mut reports = 0;
        while let Ok(packet) = radio.receive(cx, end) {
            reports += u32::from(packet[..2] == [EVENT, LE_EVENT]);
        }
        let after = work_done();
        ALL.iter().for_each(|load| load.stop());
        while ALL.iter().any(|load| load.is_busy()) {
            // The reports of this moment do not count.
            let _ = radio.receive(cx, within(cx, 5));
        }
        let now: [u32; WORK.len()] = core::array::from_fn(|n| after[n].wrapping_sub(before[n]));
        println!(
            "  {}: {now:?}, {reports} reports",
            if busy { "busy " } else { "quiet" }
        );
        for (sum, now) in done.iter_mut().zip(now) {
            *sum += now;
        }
        *heard += reports;
    }
    all
}

/// Whether each driver had enough rounds and none was wrong.
fn drivers_are_right() -> bool {
    let mut right = true;
    for load in ALL {
        let [rounds, wrong, stuck] =
            [&load.rounds, &load.wrong, &load.stuck].map(|count| count.load(Relaxed));
        println!(
            "  {}: {rounds} rounds, {wrong} wrong, {stuck} stuck",
            load.name
        );
        right &= rounds >= 20 && wrong == 0 && stuck == 0;
    }
    let [short, long] = WORST.each_ref().map(|worst| worst.load(Relaxed));
    println!("  the short pulses were at most {short} ns off, and the long ones {long} ns");
    right
}

fn test(cx: ThreadCx) -> ! {
    println!("\nradio io test");
    let board = board::Board::take().expect("only this thread takes the board");
    pulse::hear(0, FAST);
    pulse::hear(1, SLOW);
    let sent = [
        FOR_UARTS
            .send(&cx, (board.uart1, board.uart2), Deadline::NOW)
            .is_ok(),
        FOR_SPI2.send(&cx, board.display, Deadline::NOW).is_ok(),
        FOR_PULSES[0]
            .send(&cx, (board.fast, board.fast_signal), Deadline::NOW)
            .is_ok(),
        FOR_PULSES[1]
            .send(&cx, (board.slow, board.slow_signal), Deadline::NOW)
            .is_ok(),
        FOR_ONE_WIRES[0]
            .send(&cx, board.onewire0, Deadline::NOW)
            .is_ok(),
        FOR_ONE_WIRES[1]
            .send(&cx, board.onewire1, Deadline::NOW)
            .is_ok(),
    ];
    assert!(sent == [true; 6], "the queues are empty at first");
    cx.sleep(Duration::from_millis(500));

    println!("the drivers without the radio, for 5 seconds");
    ALL.iter().for_each(|load| load.start());
    cx.sleep(Duration::from_millis(5000));
    ALL.iter().for_each(|load| load.stop());
    cx.sleep(Duration::from_millis(2000));
    check(drivers_are_right(), "each driver works without the radio");

    // SAFETY: nothing else in this program uses flash commands.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let radio = match Radio::start(&cx, &mut flash) {
        Ok((radio, _)) => radio,
        Err(error) => panic!("the radio did not start: {error:?}"),
    };
    command(&cx, &radio, RESET, &[]);
    // The default, and Bluetooth LE events, which it leaves out.
    let mask = 0x2000_1FFF_FFFF_FFFF_u64.to_le_bytes();
    command(&cx, &radio, SET_EVENT_MASK, &mask);

    println!("the radio advertises, {WORK:?}");
    ALL.iter().for_each(|load| load.clear());
    advertise(&cx, &radio, true);
    let [quiet, busy] = in_turn(&cx, &radio, 8);
    advertise(&cx, &radio, false);
    println!("  all quiet times: {quiet:?}\n  all busy times:  {busy:?}");
    check(
        drivers_are_right(),
        "every byte and length is right while the radio advertises",
    );
    check(
        same(quiet.0[0], busy.0[0]),
        "it asks for air time as often while it advertises",
    );

    println!("the radio listens");
    ALL.iter().for_each(|load| load.clear());
    listen(&cx, &radio, true);
    let [quiet, busy] = in_turn(&cx, &radio, 24);
    listen(&cx, &radio, false);
    println!(
        "  all quiet times: {quiet:?}\n  all busy times:  {busy:?}, {} reports dropped",
        dropped_reports()
    );
    check(
        drivers_are_right(),
        "every byte and length is right while the radio listens",
    );
    check(
        same(quiet.0[0], busy.0[0]),
        "it asks for air time as often while it listens",
    );

    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "stack of {}: {} of {} bytes used",
            thread.name, thread.stack_used, thread.stack_size
        );
    }
    match FAILED.load(Relaxed) {
        0 => println!("radio io tests done, all passed"),
        failed => println!("radio io tests done, {failed} FAILED"),
    }
    cx.exit()
}

/// To one percent.
fn same(one: u32, two: u32) -> bool {
    one > 100 && one.abs_diff(two) * 100 <= one
}
