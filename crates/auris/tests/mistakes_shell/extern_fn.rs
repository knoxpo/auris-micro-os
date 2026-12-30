#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
extern "C" fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
//~ error at `extern "C"`: a command is a plain Rust function
