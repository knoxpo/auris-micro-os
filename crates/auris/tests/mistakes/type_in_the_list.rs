#![no_main]

#[auris::main(priority = 5, stack = 4096, threads = [u8])]
//~ error at `u8`: no associated function or constant named `THREAD` found for type `u8` in the current scope
fn main(_: auris::ThreadCx) -> ! { loop {} }
