//! Tests the board module that is made from boards/unwired.toml. Needs nothing connected to the
//! pins in that file.
//!
//! `scripts/run.sh board-test 10 "board tests done"`
#![no_std]
#![no_main]

use auris::{
    Duration, Priority, Stack, Thread, ThreadCx,
    embedded_hal::digital::{InputPin, OutputPin},
    println,
    wiring::{Button, Switch},
};
use auris_chip_esp32::pin::Pin;

auris::board!();

static STACK: Stack<4096> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);

auris::app!(TEST);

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
        board.i2c0.sda.number() == 21
            && board.i2c0.scl.number() == 22
            && board.i2c0.frequency_hz == 100_000
            && board.level.address == 0x29
            && board.battery.input.number() == 34,
        "bus, sensor and battery",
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
