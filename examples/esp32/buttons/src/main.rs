//! Prints when one of two buttons is pressed or let go. `scripts/project_test.sh` builds this
//! program as a project, and checks that it holds no radio, ADC, update or battery code.
//!
//! `scripts/run.sh buttons 10 "buttons ready"`
#![no_std]
#![no_main]

use auris::{
    Duration, Priority, Stack, Thread, ThreadCx, embedded_hal::digital::InputPin, println,
    wiring::Button,
};

auris::board!();

static STACK: Stack<4096> = Stack::new();
static WATCH: Thread = Thread::new("watch", Priority::new(5), &STACK, watch);

auris::app!(WATCH);

fn watch(cx: ThreadCx) -> ! {
    let board = board::Board::take().expect("only this thread takes the board");
    let mut buttons = [("start", board.start), ("stop", board.stop)];
    // Longer than a weak pull needs to charge a pin.
    cx.sleep(Duration::from_millis(2));
    let mut pressed = [false; 2];
    println!("buttons ready");
    loop {
        for ((name, button), before) in buttons.iter_mut().zip(&mut pressed) {
            let now = is_pressed(button);
            if now != *before {
                println!("{name} {}", if now { "pressed" } else { "let go" });
                *before = now;
            }
        }
        // Contacts bounce for less time than this, so each change is seen once.
        cx.sleep(Duration::from_millis(50));
    }
}

fn is_pressed(button: &mut Button) -> bool {
    let Ok(high) = button.input.is_high();
    high != button.active_low
}
