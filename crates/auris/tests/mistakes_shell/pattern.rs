#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, (_a, _b): (u8, u8)) -> shell::Result { Ok(()) }
//~ error at `(_a, _b)`: an argument of a command is a plain name, because the help shows it
