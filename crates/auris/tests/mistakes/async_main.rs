#![no_main]

#[auris::main(priority = 5, stack = 4096)]
async fn main() {}
//~ error at `async`: an async main needs the feature `async` of the auris package
