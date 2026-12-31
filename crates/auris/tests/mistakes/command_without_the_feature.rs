#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::command]
//~ error at `command`: cannot find `command` in `auris`
//~ also: the item is gated behind the `shell` feature
fn level() {}
