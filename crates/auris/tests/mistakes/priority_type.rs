#![no_main]

use auris::Priority;

#[auris::main(priority = Priority::new(5), stack = 4096)]
//~ error at `Priority::new(5)`: mismatched types
//~ also: expected `u8`, found `Priority`
fn main(_: auris::ThreadCx) -> ! { loop {} }
