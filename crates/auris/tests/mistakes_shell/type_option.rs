#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _percent: Option<u8>) -> shell::Result { Ok(()) }
//~ error at `Option<u8>`: a command cannot take `Option<u8>`
//~ also: it can take whole numbers such as `u8` and `i32`, `bool` and `&str`
