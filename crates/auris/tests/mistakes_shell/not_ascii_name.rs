#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn größe(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
//~ error at `größe`: the name of a command has only ASCII characters
