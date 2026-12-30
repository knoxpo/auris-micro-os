#![no_std]
#![crate_type = "lib"]

#[derive(Clone, Copy, auris::sleep::Kept)]
pub enum State { On, Off }
//~ error at `pub enum State { On, Off }`: only a struct can be kept, not an enum or a union. Keep a number for it
