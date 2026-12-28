#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::task]
//~ error at `task`: cannot find `task` in `auris`
//~ also: the item is gated behind the `r#async` feature
async fn blink() {}
