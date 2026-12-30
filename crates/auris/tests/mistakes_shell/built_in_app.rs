#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
pub static ONE: shell::App = shell::app!("crashes", [level]);

pub static COMMANDS: &shell::Commands = shell::apps![ONE];
//~ error at `shell::apps![ONE]`: evaluation panicked: an app has the name of a built-in command. `help` lists those, and a release can have `time` too
