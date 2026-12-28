#![no_main]

#[auris::main(stack = 4096)]
//~ error at `#[auris::main(stack = 4096)]`: `priority` is missing, such as `priority = 5`
fn main(_: auris::ThreadCx) -> ! { loop {} }
