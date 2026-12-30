//! Work that sleep must not cut. A press starts it, and it takes 60 seconds. The device would sleep after 10 seconds
//! without use, and waits for the end of the work.
//!
//! `scripts/run.sh stay-awake 20 "press the button"`
#![no_std]
#![no_main]

use auris::{Deadline, Duration, ThreadCx, println, sleep, wiring::ButtonEvent};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn work(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    println!("press the button");
    loop {
        if board.button.next(&cx, Deadline::NEVER) == Ok(ButtonEvent::Pressed) {
            // Longer than the work should ever take. After that the device warns, and still stays awake.
            let _awake = sleep::stay_awake("calibration", Duration::from_millis(120_000));
            calibrate(&cx);
        }
        // From here on it may sleep again.
    }
}

/// Stands for work that takes a while, with pauses in which the device must not sleep either.
fn calibrate(cx: &ThreadCx) {
    for step in 1..=6 {
        cx.sleep(Duration::from_millis(10_000));
        println!("step {step} of 6");
    }
}
