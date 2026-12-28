#![no_main]

#[auris::main(priority = 5, stack = 5000)]
//~ error at `5000`: evaluation panicked: a stack is a multiple of 16, at least 1024
fn main(_: auris::ThreadCx) -> ! { loop {} }
