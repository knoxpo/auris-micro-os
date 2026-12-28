#![no_main]

#[auris::main(priority = 5)]
//~ error at `#[auris::main(priority = 5)]`: `stack` is missing, such as `stack = 4096`
fn main(_: auris::ThreadCx) -> ! { loop {} }
