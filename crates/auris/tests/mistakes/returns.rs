#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) {}
//~ error at `fn main(_: auris::ThreadCx)`: a thread looks like `fn main(cx: ThreadCx) -> !`. It never returns, but can end with `cx.exit()`
