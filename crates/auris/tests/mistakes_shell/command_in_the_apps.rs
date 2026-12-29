#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static COMMANDS: &shell::Commands = shell::apps![level];
//~ error at `shell::apps![level]`: mismatched types
