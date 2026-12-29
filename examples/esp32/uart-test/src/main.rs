//! Tests UART1 and UART2 on a bare board, with nothing wired to pins 27, 32 and 33:
//!
//! `scripts/run.sh uart-test 120 "uart tests done"`
//!
//! It erases 4 KiB of flash that is for tests: reserved in Micro, the first of the settings in Lite
//! and Nano.
//!
//! The chip can lead the output of one UART to the input of the other, so no wire is needed. This
//! does not show that a real device, a long wire or another clock works.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Deadline, Duration, Priority, Stack, Thread, ThreadCx,
    embedded_io::{Read, Write},
    println,
    wiring::{Uart, UartError},
};
use auris_chip_esp32::{
    pin::Pin,
    uart::{Port, hear},
};

mod flash;
mod frames;

auris::board!();

/// The outputs of UART1 and UART2.
const ONE: Pin = Pin::new(27).expect("exists");
const TWO: Pin = Pin::new(32).expect("exists");

static STACK: Stack<8192> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);
static OTHER_STACK: Stack<2048> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(2), &OTHER_STACK, other);

auris::app!(TEST, OTHER);

static FAILED: AtomicU32 = AtomicU32::new(0);

/// Notes and prints one result.
fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

/// Shows whether a thread of a lower priority gets the processor while the test waits.
static OTHER_RUNS: AtomicU32 = AtomicU32::new(0);

fn other(_: ThreadCx) -> ! {
    loop {
        OTHER_RUNS.fetch_add(1, Relaxed);
    }
}

fn within(cx: &ThreadCx, ms: u64) -> Deadline {
    Deadline::at(cx.now() + Duration::from_millis(ms))
}

fn test(cx: ThreadCx) -> ! {
    println!("\nuart test");
    let board = board::Board::take().expect("only this thread takes the board");
    let (mut one, mut two) = (board.uart1, board.uart2);
    from_the_board_file(&cx, &mut one, &mut two);
    drop((one, two));
    check(ONE.read(), "a line that nobody has stays high");
    frames::run(&cx);
    flash::run(&cx);
    match FAILED.load(Relaxed) {
        0 => println!("uart tests done, all passed"),
        failed => println!("uart tests done, {failed} FAILED"),
    }
    cx.exit()
}

/// What a program sees: the ports of the board module.
fn from_the_board_file(cx: &ThreadCx, one: &mut Uart, two: &mut Uart) {
    let mut bytes = [0; 64];
    check(ONE.read(), "the line to the device is high from the start");

    let (from, runs) = (cx.now(), OTHER_RUNS.load(Relaxed));
    let nothing = one.read(cx, &mut bytes, within(cx, 20));
    let waited = (cx.now() - from).as_micros();
    println!("{nothing:?} after {waited} us");
    check(
        nothing == Err(UartError::TimedOut) && (20_000..22_000).contains(&waited),
        "a quiet line ends at the deadline",
    );
    check(
        OTHER_RUNS.load(Relaxed) != runs,
        "other threads run meanwhile",
    );
    check(
        one.read(cx, &mut bytes, Deadline::NOW) == Err(UartError::TimedOut),
        "a read that must not wait returns",
    );
    check(
        two.write(cx, b"x", Deadline::NEVER) == Err(UartError::NoPin),
        "a port without an output says so",
    );

    // Both listen to UART1 now.
    hear(Port::One, ONE);
    hear(Port::Two, ONE);
    let text = b"The quick brown fox jumps over the lazy dog";
    let mut right = one.write(cx, text, within(cx, 100)).is_ok();
    right &= one.flush(cx, within(cx, 100)).is_ok();
    for uart in [&mut *one, &mut *two] {
        let mut uart = uart.in_thread(cx, Duration::from_millis(100));
        bytes = [0; 64];
        right &= uart.read_exact(&mut bytes[..text.len()]).is_ok() && bytes.starts_with(text);
    }
    check(
        right,
        "both ports have the settings of the board file, and hear a text",
    );

    // 200 bytes at 38,400 baud and 12 bits need 62 ms, and the hardware holds 126 of them. In 5 ms, 16
    // of them leave.
    let mut slow = one.in_thread(cx, Duration::from_millis(5));
    check(
        slow.write_all(&[b'-'; 200]).is_ok(),
        "a short limit is enough for a write if the line moves",
    );
    check(
        slow.flush() == Err(UartError::TimedOut),
        "a flush ends at its limit",
    );
    let late = one.write(cx, &[b'-'; 200], within(cx, 5));
    check(
        late == Err(UartError::TimedOut),
        "a write ends at its deadline",
    );
    check(
        one.write(cx, &[b'-'; 126], Deadline::NOW) == Err(UartError::TimedOut),
        "a write that must not wait returns",
    );
    check(
        one.flush(cx, Deadline::NEVER).is_ok(),
        "a flush without a deadline ends",
    );
}
