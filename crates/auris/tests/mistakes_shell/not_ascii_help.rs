#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

/// Sets 0 to 100 °C
//~ error at `/// Sets 0 to 100 °C`: this comment is the help of the command, so it has only ASCII characters
#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
