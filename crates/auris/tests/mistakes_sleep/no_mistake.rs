//! Compiles without a warning.
#![no_std]
#![crate_type = "lib"]
#![deny(warnings)]

use auris::sleep::Kept;

#[derive(Clone, Copy, Kept)]
pub struct Best(pub u16, pub [bool; 3]);

#[auris::kept]
pub static BEST: Kept<Best> = Kept::new();
