#![no_main]

#[auris::main(
    priority = 5,
    stack = 4096,
    priority = 6,
    //~ error at `priority`: `priority` is there twice
)]
fn main(_: auris::ThreadCx) -> ! { loop {} }
