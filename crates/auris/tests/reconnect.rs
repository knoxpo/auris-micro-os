//! Gate C-01 over the real Bluetooth host: a device with state and leases, the proofs and the sealing, two phones, and at
//! least 200 disconnects at random moments of every stage. The radio, the phones and the flash are simulated.
//!
//! `AURIS_SEED=7 cargo test ...` runs it with other numbers. Each start of the device prints its own seed.
#![deny(warnings)]

#[path = "../../protocol/src/tests/app.rs"]
#[allow(dead_code, reason = "shared with the simulation of the protocol")]
mod app;
#[path = "reconnect/breaks.rs"]
mod breaks;
#[path = "reconnect/remote.rs"]
mod remote;
#[path = "secured/world.rs"]
#[allow(dead_code, reason = "shared with `secured.rs`")]
mod world;

use world::{aes, device, fan, flash, kept, person, phone};

/// How many phones the device serves at once.
const CONNECTIONS: usize = 2;

#[auris::task]
async fn all() {
    breaks::run().await;
    world::done();
}

#[test]
fn after_200_disconnects_the_state_is_right_and_nothing_runs_without_a_lease() {
    world::run(all);
}
