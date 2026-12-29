#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
unsafe fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
//~ error at `unsafe`: the system starts this function, so it cannot be `unsafe`
