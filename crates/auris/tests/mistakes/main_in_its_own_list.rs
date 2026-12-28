#![no_main]

#[auris::main(
    priority = 5,
    stack = 4096,
    threads = [main],
    //~ error at `main`: main starts itself, so it does not belong in its own list
)]
fn main(_: auris::ThreadCx) -> ! { loop {} }
