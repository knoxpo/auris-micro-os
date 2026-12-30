#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _percent: f32) -> shell::Result { Ok(()) }
//~ error at `f32`: a command cannot take `f32`
//~ also: it can take whole numbers such as `u8` and `i32`, `bool` and `&str`
