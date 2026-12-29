#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
pub static SHELL: shell::App = shell::app!("lights", [level]);

pub static COMMANDS: &shell::Commands = shell::commands![SHELL];
//~ error at `SHELL`: cannot find type `SHELL` in this scope
