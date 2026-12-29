#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

/// xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _percent: u8) -> shell::Result { Ok(()) }
#[auris::command]
fn restart(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }

/// First line
///
/// Second part, with a character that the help does not get: °C
#[auris::command]
fn scene(_: &ThreadCx, _: &mut Out, _name: &str, _on: bool, _at: i16) -> shell::Result { Ok(()) }

pub static SHELL: shell::App = shell::app!("my-lights_012345", [level, restart, scene]);
pub static COMMANDS: &shell::Commands = shell::apps![SHELL];
