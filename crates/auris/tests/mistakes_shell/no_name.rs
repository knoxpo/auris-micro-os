#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _: u8) -> shell::Result { Ok(()) }
//~ error at `_`: an argument of a command is a plain name, because the help shows it
