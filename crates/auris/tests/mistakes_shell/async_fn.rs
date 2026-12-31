#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
async fn level(_: &ThreadCx, _: &mut Out<'_>) -> shell::Result { Ok(()) }
//~ error at `async`: a command is not async. It runs in the thread of the shell, and may block
