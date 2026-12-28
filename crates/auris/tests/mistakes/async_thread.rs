#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(priority = 5, stack = 4096)]
async fn level(_: auris::ThreadCx) -> ! { loop {} }
//~ error at `async`: a thread is not async. Use `#[auris::task]`, and spawn the task in an async main
