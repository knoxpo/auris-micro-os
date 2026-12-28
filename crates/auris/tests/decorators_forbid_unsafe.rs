//! The decorators work in a program that forbids unsafe code.
#![forbid(unsafe_code)]
#![deny(warnings)]

use auris::ThreadCx;

#[auris::main(priority = 1, stack = 1024)]
fn main_thread(_: ThreadCx) -> ! {
    unreachable!()
}

#[test]
fn compiles() {}
