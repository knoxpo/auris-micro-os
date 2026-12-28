#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn help(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static SHELL: shell::App = shell::app!("lights", [help]);
//~ error at `shell::app!("lights", [help])`: evaluation panicked: an app cannot have a command `help`, because `help` lists its commands
