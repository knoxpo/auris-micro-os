#![no_main]

static OLD: u8 = 5;

#[auris::main(priority = 5, stack = 4096, supervisor = OLD)]
//~ error at `OLD`: mismatched types
//~ also: expected `&Supervisor`, found `&u8`
fn main(_: auris::ThreadCx) -> ! { loop {} }
