//! Tests the board module that is made from boards/unwired.toml. Needs nothing connected to the
//! pins in that file. So it does not show that devices on the bus work, or that a voltage is right.
//!
//! `scripts/run.sh board-test 20 "board tests done"`
#![no_std]
#![no_main]

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx,
    embedded_hal::{
        digital::{InputPin, OutputPin},
        i2c::{Error, ErrorKind, I2c, NoAcknowledgeSource::Address},
    },
    println,
    wiring::{AnalogError, Button, I2cDevice, Switch},
};
use auris_chip_esp32::pin::Pin;

auris::board!();

static STACK: Stack<4096> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);

/// Has the second device on the bus. More urgent, so that it comes in between.
static OTHER_STACK: Stack<4096> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(6), &OTHER_STACK, other);
static DEVICE: Queue<I2cDevice, 1> = Queue::new();
static ANSWERS: Queue<u32, 1> = Queue::new();

auris::app!(TEST, OTHER);

const TRIES: u32 = 100;

/// How many of the tries said, as they should, that no such device is there.
fn missing(cx: &ThreadCx, device: &I2cDevice) -> u32 {
    let mut i2c = device.bus.in_thread(cx);
    let mut missing = 0;
    for _ in 0..TRIES {
        let result = i2c.write(device.address, &[0]);
        let kind = result.map_err(|error| error.kind());
        missing += u32::from(kind == Err(ErrorKind::NoAcknowledge(Address)));
    }
    missing
}

fn other(cx: ThreadCx) -> ! {
    let device = DEVICE.receive(&cx, Deadline::NEVER);
    let found = device.map_or(0, |device| missing(&cx, &device));
    let _ = ANSWERS.send(&cx, found, Deadline::NEVER);
    cx.exit()
}

/// What is really on the pin. A program has no other way to know its number.
fn level(pin: u8) -> bool {
    Pin::new(pin).expect("is in the board file").read()
}

fn test(cx: ThreadCx) -> ! {
    let mut failed = 0;
    let mut check = |passed: bool, name: &str| {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        failed += u32::from(!passed);
    };
    // Longer than a weak pull needs to charge a pin.
    let settle = || cx.sleep(Duration::from_millis(2));

    let mut board = board::Board::take().expect("only this thread takes the board");
    settle();
    check(board::Board::take().is_none(), "the board is there once");
    check(!level(23), "light is off at first, which is low");
    check(level(25), "pump is off at first, which is high");

    let mut follows = true;
    let outputs: [(&mut Switch, u8); 2] = [(&mut board.light, 23), (&mut board.pump, 25)];
    for (device, pin) in outputs {
        for on in [true, false, true, false] {
            let high = on != device.active_low;
            let Ok(()) = device.output.set_state(high.into());
            settle();
            follows &= level(pin) == high;
        }
    }
    check(follows, "light and pump switch their pins");

    check(
        !pressed(&mut board.start),
        "start is pulled up, not pressed",
    );
    check(
        !pressed(&mut board.stop),
        "stop is pulled down, not pressed",
    );
    check(
        board.start.edge_interrupt && board.start.debounce_ms == 50 && board.stop.debounce_ms == 20,
        "settings of the buttons",
    );
    check(
        board.level.address == 0x29 && board.clock.address == 0x68,
        "addresses of the devices on the bus",
    );
    let sent = DEVICE.send(&cx, board.clock, Deadline::NOW).is_ok();
    let mine = missing(&cx, &board.level);
    let end = Deadline::at(cx.now() + Duration::from_millis(5000));
    let others = ANSWERS.receive(&cx, end);
    println!("no device in {mine} and {others:?} of {TRIES} tries");
    check(
        sent && mine == TRIES && others == Ok(TRIES),
        "two threads on one bus, and nobody answers",
    );
    // Nothing decides the voltage of an open pin, but there has to be a reading.
    let voltage = board.battery.input.millivolts(&cx);
    println!("open pin of the battery: {voltage:?} mV");
    check(
        !matches!(voltage, Err(AnalogError::InUse | AnalogError::NoResult)),
        "the ADC reads the pin of the battery",
    );
    match failed {
        0 => println!("board tests done, all passed"),
        _ => println!("board tests done, FAILED"),
    }
    cx.exit()
}

fn pressed(button: &mut Button) -> bool {
    let Ok(high) = button.input.is_high();
    high != button.active_low
}
