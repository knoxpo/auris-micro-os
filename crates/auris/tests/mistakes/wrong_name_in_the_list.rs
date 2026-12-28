#![no_main]

#[auris::main(priority = 5, stack = 4096, threads = [levle])]
//~ error at `levle`: cannot find type `levle` in this scope
//~ also: similarly named enum `level` defined here
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(priority = 5, stack = 4096)]
fn level(_: auris::ThreadCx) -> ! { loop {} }
