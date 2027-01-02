//! One program for three unlike lights: an LED on a pin, an LED on PWM, and a strip of LEDs as one light. It does
//! not know which one it has: the board file names it, and `Cargo.toml` brings its driver. The three examples
//! that build this file, `examples/esp32/lamp-pin`, `lamp-pwm` and `lamp-strip`, differ in nothing else.
//!
//! `scripts/run.sh lamp-strip 20 "lamp done"`, and the same with the other two.
//!
//! It works with nothing connected, and then shows only that the driver accepts each call.
#![no_std]
#![no_main]

use auris::{
    Duration, ThreadCx,
    device::{light::v1::Light, wait},
    println,
};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn blink(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    signal(&cx, board.lamp.in_thread(&cx));
    println!("lamp done");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

/// Blinks three times. It works with every light.
fn signal(cx: &ThreadCx, mut lamp: impl Light) {
    for on in [true, false, true, false, true, false] {
        match wait(lamp.turn(on)) {
            Ok(()) => println!("lamp is {}", if on { "on" } else { "off" }),
            Err(error) => println!("no light: {error:?}"),
        }
        cx.sleep(Duration::from_millis(500));
    }
}
