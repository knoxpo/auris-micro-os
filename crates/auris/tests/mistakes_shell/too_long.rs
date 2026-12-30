#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

/// xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
#[auris::command]
fn level(_: &ThreadCx, _: &mut Out, _percent: u8) -> shell::Result { Ok(()) }
//~ error at `level`: the name, the arguments and the help of this command have 97 characters together, and there is room for 96. The help is the comment up to its first empty line
