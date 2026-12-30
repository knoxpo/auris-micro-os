#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn restart(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static COMMANDS: &shell::Commands = shell::commands![restart];
//~ error at `shell::commands![restart]`: evaluation panicked: a command has the name of a built-in one. `help` lists those, and a release can have `time` too
