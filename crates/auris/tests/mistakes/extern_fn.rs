#![no_main]

#[auris::main(priority = 5, stack = 4096)]
extern "C" fn main(_: auris::ThreadCx) -> ! { loop {} }
//~ error at `extern "C"`: a thread is a plain Rust function
