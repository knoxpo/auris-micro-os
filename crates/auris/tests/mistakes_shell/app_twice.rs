#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
pub static ONE: shell::App = shell::app!("lights", [level]);
pub static TWO: shell::App = shell::app!("lights", [level]);

pub static COMMANDS: &shell::Commands = shell::apps![ONE, TWO];
//~ error at `shell::apps![ONE, TWO]`: evaluation panicked: two apps have the same name
