#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _percent: [u8; 4]) -> shell::Result { Ok(()) }
//~ error at `[u8; 4]`: a command cannot take `[u8; 4]`
//~ also: it can take whole numbers such as `u8` and `i32`, `bool` and `&str`
