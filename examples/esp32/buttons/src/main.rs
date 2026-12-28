//! Prints when one of two buttons is pressed, held for long, or let go. `scripts/project_test.sh`
//! builds this program as a project, and checks that it holds no radio, ADC, update or battery code.
//!
//! `scripts/run.sh buttons 10 "buttons ready"`
#![no_std]
#![no_main]

use auris::{ThreadCx, println, wiring::Button};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn watch(cx: ThreadCx) -> ! {
    let board = board::Board::take().expect("only this thread takes the board");
    let mut buttons = [("start", board.start), ("stop", board.stop)];
    println!("buttons ready");
    loop {
        for (name, button) in &mut buttons {
            if let Some(event) = button.poll(&cx) {
                println!("{name}: {event:?}");
            }
        }
        cx.sleep(Button::POLL);
    }
}
