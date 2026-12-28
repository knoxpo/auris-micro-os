#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _name: &'static str) -> shell::Result { Ok(()) }
//~ error at `'static`: the text is gone when the command has ended, so write `&str`
