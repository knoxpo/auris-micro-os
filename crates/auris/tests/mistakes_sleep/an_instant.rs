//! It counts from the last start.
#![no_std]
#![crate_type = "lib"]

#[auris::kept]
pub static LAST: auris::sleep::Kept<auris::Instant> = auris::sleep::Kept::new();
//~ error at `auris::sleep::Kept<auris::Instant>`: the trait bound `Instant: Keep` is not satisfied
