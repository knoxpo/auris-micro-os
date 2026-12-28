#![no_main]

#[auris::main(
    priority = 5,
    stack = 4096,
    threads = [
        level,
        level,
        //~ error at `level`: this thread is in the list twice
    ],
)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(priority = 5, stack = 4096)]
fn level(_: auris::ThreadCx) -> ! { loop {} }
