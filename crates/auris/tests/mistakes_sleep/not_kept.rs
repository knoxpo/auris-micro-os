#![no_std]
#![crate_type = "lib"]

#[auris::kept]
pub static COUNT: u32 = 0;
//~ error at `COUNT: u32`: mismatched types
