#![no_main]

#[auris::main(priority = 5, stack = 4096)]
async fn main(_cx: auris::ThreadCx) {}
//~ error at `_cx`: mismatched types
//~ also: expected `ThreadCx`, found `Spawner`
