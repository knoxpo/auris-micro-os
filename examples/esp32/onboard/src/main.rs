//! Tests the button and light drivers with the parts that an ESP32 DevKit V1 has on it: the light at
//! D2 is on while BOOT is held. It prints `onboard: button ok` after a short press and a long one.
//! Only a person can say whether the light did the same.
//!
//! `scripts/run.sh onboard 120 "onboard: button ok"`
#![no_std]
#![no_main]

use auris::{
    Priority, Stack, Thread, ThreadCx, println,
    wiring::{Button, ButtonEvent},
};

auris::board!();

static STACK: Stack<4096> = Stack::new();
static WATCH: Thread = Thread::new("watch", Priority::new(5), &STACK, watch);

auris::app!(WATCH);

fn watch(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    println!("press BOOT briefly, then hold it for two seconds. The light at D2 follows it");
    let (mut long, mut short_seen, mut long_seen, mut done) = (false, false, false, false);
    loop {
        if let Some(event) = board.boot.poll(&cx) {
            println!("boot: {event:?}");
            match event {
                ButtonEvent::Pressed => long = false,
                ButtonEvent::LongPressed => long = true,
                ButtonEvent::Released if long => long_seen = true,
                ButtonEvent::Released => short_seen = true,
            }
        }
        board.light.set(board.boot.is_pressed());
        if short_seen && long_seen && !done {
            done = true;
            println!("onboard: button ok");
        }
        cx.sleep(Button::POLL);
    }
}
