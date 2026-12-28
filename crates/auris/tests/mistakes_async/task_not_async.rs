#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::task]
fn blink() {}
//~ error at `fn blink()`: task functions must be async
