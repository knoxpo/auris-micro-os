//! `app!` works in a program that forbids unsafe code.
#![forbid(unsafe_code)]

use auris::{Priority, Stack, Thread};

static STACK: Stack<1024> = Stack::new();
static ONE: Thread = Thread::new("one", Priority::new(1), &STACK, |_| unreachable!());

auris::app!(ONE);

#[test]
fn compiles() {}
