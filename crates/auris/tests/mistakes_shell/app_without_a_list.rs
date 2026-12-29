#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

pub static SHELL: shell::App = shell::app!("lights", level);
//~ error at `shell::app!("lights", level)`: an app has a name and a list of commands, such as `shell::app!("lights", [level, scene])`
