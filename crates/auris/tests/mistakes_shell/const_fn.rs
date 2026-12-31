#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
const fn level(_: &ThreadCx, _: &mut Out) -> shell::Result { Ok(()) }
//~ error at `const`: a command cannot be `const`
