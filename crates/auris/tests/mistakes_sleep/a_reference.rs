//! After a new start, it would point at nothing.
#![no_std]
#![crate_type = "lib"]

#[auris::kept]
pub static NAME: auris::sleep::Kept<&'static str> = auris::sleep::Kept::new();
//~ error at `auris::sleep::Kept<&'static str>`: the trait bound `&'static str: Keep` is not satisfied
