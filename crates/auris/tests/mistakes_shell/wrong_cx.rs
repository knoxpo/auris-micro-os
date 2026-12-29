#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &u8, _: &mut Out) -> shell::Result { Ok(()) }
//~ error at `_`: mismatched types
