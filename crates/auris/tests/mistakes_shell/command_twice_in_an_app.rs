#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static SHELL: shell::App = shell::app!("lights", [level, level]);
//~ error at `shell::app!("lights", [level, level])`: evaluation panicked: two commands have the same name
