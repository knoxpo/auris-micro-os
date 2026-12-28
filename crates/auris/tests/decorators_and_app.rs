//! `app!` takes threads with and without a decorator together, in a program that forbids unsafe code.
#![forbid(unsafe_code)]
#![deny(warnings)]

use auris::{Priority, Stack, Thread, ThreadCx};

static STACK: Stack<1024> = Stack::new();
static OLD: Thread = Thread::new("old", Priority::new(1), &STACK, |_| unreachable!());

#[auris::thread(priority = 5, stack = 1024)]
fn new(_: ThreadCx) -> ! {
    unreachable!()
}

auris::app!(OLD, new::THREAD);

#[test]
fn compiles() {}
