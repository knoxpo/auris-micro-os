#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main<T>(_: auris::ThreadCx) -> ! { loop {} }
//~ error at `<T>`: a thread cannot be generic
