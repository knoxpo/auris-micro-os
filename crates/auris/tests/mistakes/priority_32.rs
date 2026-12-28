#![no_main]

#[auris::main(priority = 32, stack = 4096)]
//~ error at `32`: evaluation panicked: a priority is 1 to 31
fn main(_: auris::ThreadCx) -> ! { loop {} }
