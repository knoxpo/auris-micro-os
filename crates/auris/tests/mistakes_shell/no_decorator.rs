#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static COMMANDS: &shell::Commands = shell::commands![level];
//~ error at `level`: cannot find type `level` in this scope
//~ also: a function named `level` exists in another namespace
