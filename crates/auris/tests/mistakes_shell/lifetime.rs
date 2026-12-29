#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level<'a>(_: &ThreadCx, _: &mut Out, _name: &'a str) -> shell::Result { Ok(()) }
//~ error at `<'a>`: a command cannot be generic
