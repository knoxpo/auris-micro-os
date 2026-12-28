#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(prio = 5, stack = 4096)]
//~ error at `prio`: there is no setting `prio`. There are `priority` and `stack`
fn level(_: auris::ThreadCx) -> ! { loop {} }
