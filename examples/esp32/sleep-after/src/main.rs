//! Counts how often a button was pressed. After 5 minutes without a press, the device sleeps until the next one. The
//! program has no line for that: `after` in `auris.toml` does it, and the button counts as use by itself.
//!
//! `scripts/run.sh sleep-after 20 "counting"`
#![no_std]
#![no_main]

use auris::{
    Deadline, ThreadCx, println,
    sleep::{self, Wake},
    wiring::ButtonEvent,
};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn count(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    println!("counting");
    let mut presses = 0;
    loop {
        // The press that wakes the device comes in here too.
        if let Ok(ButtonEvent::Pressed) = board.button.next(&cx, Deadline::NEVER) {
            presses += 1;
            // What ended the last long sleep, if there was one.
            let slept = matches!(sleep::woken(), Some(Wake::Buttons(_)));
            println!("{presses} presses, has slept: {slept}");
        }
    }
}
