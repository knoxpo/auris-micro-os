#![no_main]

#[auris::main(priority = 5, stack = 4096)]
async fn main() {}
//~ error at `async fn main()`: an async main looks like `async fn main(spawner: Spawner)`
