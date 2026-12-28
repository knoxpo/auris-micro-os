#![no_main]

#[auris::main(priority = 5, stack = 4096)]
const fn main(_: auris::ThreadCx) -> ! { loop {} }
//~ error at `const`: a thread cannot be `const`
