#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(priority = 5, stack = 4096)]
fn level(_: auris::ThreadCx) -> ! { loop {} }
//~ warning at `level`: function `level` is never used
