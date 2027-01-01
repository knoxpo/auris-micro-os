/*
 * The two files that the scene on the home page writes. This project was created with `auris new`
 * and built with `auris build`, both from commit 154a339. The times are from an earlier build, at e02babc.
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

use auris::{ThreadCx, println, wiring::Button};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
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
export const lampBuild = { program: 41, seconds: ['13.79', '11.15'] };
export const lampDrivers = `Drivers in the board file
  auris-gpio-button: for start
  auris-gpio-led: for lamp`;
