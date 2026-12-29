//! The same device and phones as in `secured.rs`, while connections break and the power goes. It has a file of its own
//! because each file has a time limit.
#![deny(warnings)]

#[path = "secured/breaks.rs"]
mod breaks;
#[path = "secured/world.rs"]
#[allow(dead_code, reason = "shared with `secured.rs`")]
mod world;

use world::{aes, device, flash, phone};

/// How many phones the device serves at once.
const CONNECTIONS: usize = 2;

#[auris::task]
async fn all() {
    breaks::run().await;
    world::done();
}

#[test]
fn after_each_break_and_each_power_cut_the_phones_get_in() {
    world::run(all);
}
