#![no_std]
#![crate_type = "lib"]

#[derive(Clone, Copy, auris::sleep::Kept)]
pub struct Nothing;
//~ error at `Nothing`: this struct has nothing to keep
