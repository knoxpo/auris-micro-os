//! From the first contact of a phone to its sealed messages: a device as a program would write it, with its door in a
//! less urgent thread, and phones that prove who they are. The Bluetooth host is the real one on both sides. The radio
//! and the flash are simulated. There is one kernel for each test file, so everything is in one test.
#![deny(warnings)]

#[path = "secured/cases.rs"]
mod cases;
#[path = "secured/relay.rs"]
mod relay;
#[path = "secured/world.rs"]
mod world;

use world::{aes, air, device, label, person, phone};

/// How many phones the device serves at once.
const CONNECTIONS: usize = 2;

#[auris::task]
async fn all() {
    cases::run().await;
    relay::run().await;
    world::done();
}

#[test]
fn a_phone_proves_itself_and_then_everything_is_sealed() {
    world::run(all);
}
