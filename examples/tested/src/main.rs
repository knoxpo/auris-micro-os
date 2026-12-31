//! A program with tests and a measurement. In this folder, `auris test` runs the files in tests/ on the
//! board, `auris test --emulator` without one, and `auris bench` runs those in benches/.
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    loop {
        println!("the program, not a test");
        cx.sleep(Duration::from_millis(1000));
    }
}
