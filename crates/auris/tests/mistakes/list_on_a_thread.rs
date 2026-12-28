#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(priority = 5, stack = 4096, threads = [main])]
//~ error at `threads`: only `#[auris::main]` takes `threads`
fn level(_: auris::ThreadCx) -> ! { loop {} }
