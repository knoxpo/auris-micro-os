#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command(name = "level")]
//~ error at `name = "level"`: `#[auris::command]` takes no settings
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
