#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static SHELL: shell::App = shell::app!("my lights", [level]);
//~ error at `shell::app!("my lights", [level])`: evaluation panicked: the name of an app has 1 to 16 characters: letters, digits, - and _
