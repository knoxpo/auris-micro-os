/*
 * The two files that the scene on the home page writes. This project was created with `auris new`
 * and built with `auris build`, both from commit e02babc of the branch phase/3-boards-and-sdk.
 */

/** What `auris new` writes for this board. */
export const newBoardFile = `schema = 1

[board]
name = "ESP32 DevKit V1"
target = "esp32-wroom-32"
usb_serial = "CP2102"`;

export const boardFile = `${newBoardFile}

[devices.start]
driver = "auris-gpio-button"
bind = { input = 32 }
active_low = true
pull = "up"

[devices.lamp]
driver = "auris-gpio-led"
bind = { output = 23 }`;

export const lampProgram = `#![no_std]
#![no_main]

use auris::{Priority, Stack, Thread, ThreadCx, println, wiring::Button};

auris::board!();

static STACK: Stack<4096> = Stack::new();
static WATCH: Thread = Thread::new("watch", Priority::new(5), &STACK, watch);

auris::app!(WATCH);

fn watch(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only one thread takes the board");
    println!("ready");
    loop {
        if let Some(event) = board.start.poll(&cx) {
            println!("start: {event:?}");
            board.lamp.set(board.start.is_pressed());
        }
        cx.sleep(Button::POLL);
    }
}`;

/** What the build of these files reported. */
export const lampBuild = { program: 80, seconds: ['13.79', '11.15'] };
export const lampDrivers = `Drivers in the board file
  auris-gpio-button: for start
  auris-gpio-led: for lamp`;
