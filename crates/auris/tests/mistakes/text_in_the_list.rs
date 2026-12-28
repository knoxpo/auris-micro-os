#![no_main]

#[auris::main(priority = 5, stack = 4096, threads = ["level"])]
//~ error at `"level"`: only a name can stand here, such as `threads = [level]`
fn main(_: auris::ThreadCx) -> ! { loop {} }
