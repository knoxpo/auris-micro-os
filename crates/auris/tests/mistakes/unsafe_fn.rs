#![no_main]

#[auris::main(priority = 5, stack = 4096)]
unsafe fn main(_: auris::ThreadCx) -> ! { loop {} }
//~ error at `unsafe`: the system starts this function, so it cannot be `unsafe`
