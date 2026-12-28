#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: &auris::ThreadCx) -> ! { loop {} }
//~ error at `main`: mismatched types
//~ also: expected fn pointer, found fn item
