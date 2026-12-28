#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level<T>(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
//~ error at `<T>`: a command cannot be generic
