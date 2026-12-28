#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static COMMANDS: &shell::Commands = shell::commands![level, level];
//~ error at `shell::commands![level, level]`: evaluation panicked: two commands have the same name
