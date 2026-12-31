//! How long it takes to read the clock, and to put a number through a queue.
#![no_std]
#![no_main]

use core::hint::black_box;

use auris::{Deadline, Queue, ThreadCx, bench};

static NUMBERS: Queue<u32, 4> = Queue::new();

#[auris::main(priority = 5, stack = 8192)]
fn main(cx: ThreadCx) -> ! {
    bench::run("reading the clock", 10_000, || {
        black_box(cx.now());
    });
    bench::run("a number through a queue", 10_000, || {
        let _ = NUMBERS.send(&cx, black_box(1), Deadline::NEVER);
        black_box(NUMBERS.receive(&cx, Deadline::NEVER).ok());
    });
    bench::done()
}
