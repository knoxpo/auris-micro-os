#![no_main]

#[auris::main]
//~ error at `#[auris::main]`: `priority` is missing, such as `priority = 5`
fn main(_: auris::ThreadCx) -> ! { loop {} }
