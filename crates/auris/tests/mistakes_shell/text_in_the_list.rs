#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static COMMANDS: &shell::Commands = shell::commands!["level"];
//~ error at `shell::commands!["level"]`: only names of commands can stand here, such as `shell::commands![level, scene]`
