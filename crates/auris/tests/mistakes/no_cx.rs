#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main() -> ! { loop {} }
//~ error at `fn main() -> !`: a thread looks like `fn main(cx: ThreadCx) -> !`. It never returns, but can end with `cx.exit()`
