//! A queue keeps the order, holds no more than it has room for, and a wait for nothing ends.
#![no_std]
#![no_main]

use auris::{Deadline, Duration, Queue, ThreadCx, test};

static NUMBERS: Queue<u32, 4> = Queue::new();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let soon = |cx: &ThreadCx| Deadline::at(cx.now() + Duration::from_millis(10));
    for n in 1..=4 {
        test::check(NUMBERS.send(&cx, n, soon(&cx)).is_ok(), "takes a number");
    }
    test::check(
        NUMBERS.send(&cx, 5, soon(&cx)).is_err(),
        "refuses one too many",
    );
    for n in 1..=4 {
        test::check(NUMBERS.receive(&cx, soon(&cx)) == Ok(n), "keeps the order");
    }
    let start = cx.now();
    test::check(
        NUMBERS.receive(&cx, soon(&cx)).is_err(),
        "a wait for nothing ends",
    );
    test::check(
        cx.now().as_micros() - start.as_micros() >= 10_000,
        "and not before its time",
    );
    test::skip("a sensor", "the board file names none");
    test::done()
}
