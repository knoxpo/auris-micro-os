#![no_main]

// The code of the decorator has this name too.
#[auris::main(priority = 5, stack = 4096)]
async fn spawner(_spawner: auris::Spawner) {}
