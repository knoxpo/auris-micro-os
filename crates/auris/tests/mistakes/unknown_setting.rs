#![no_main]

#[auris::main(prio = 5, stack = 4096)]
//~ error at `prio`: there is no setting `prio`. There are `priority`, `stack`, `threads` and `supervisor`
fn main(_: auris::ThreadCx) -> ! { loop {} }
