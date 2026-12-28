#![no_main]

#[auris::main(priority = 5, stack = 4096, threads = [level])]
//~ error at `level`: cannot find type `level` in this scope
//~ also: a function named `level` exists in another namespace
fn main(_: auris::ThreadCx) -> ! { loop {} }

fn level(_: auris::ThreadCx) -> ! { loop {} }
