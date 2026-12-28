#![no_main]

#[auris::thread(priority = 5, stack = 4096)]
//~ error at `#[auris::thread(priority = 5, stack = 4096)]`: this belongs on a function
struct Level;
