#![no_main]

#[auris::main(priority = 5, stack = 4096, threads = [level::THREAD])]
//~ error at `THREAD`: no variant named `THREAD` found for enum `level`
fn main(_: auris::ThreadCx) -> ! { loop {} }

#[auris::thread(priority = 5, stack = 4096)]
fn level(_: auris::ThreadCx) -> ! { loop {} }
