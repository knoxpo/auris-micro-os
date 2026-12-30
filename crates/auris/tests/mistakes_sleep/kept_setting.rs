#![no_std]
#![crate_type = "lib"]

#[auris::kept(slow)]
//~ error at `slow`: `#[auris::kept]` takes nothing
pub static COUNT: auris::sleep::Kept<u32> = auris::sleep::Kept::new();
