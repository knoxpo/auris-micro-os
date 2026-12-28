#![no_main]

#[auris::main(priority = 5, stack = 4096)]
async fn main() {}
//~ error at `async`: main cannot be async yet
