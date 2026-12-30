#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(cx: ThreadCx, out: &mut Out) -> shell::Result { todo!() }
//~ error at `fn level(cx: ThreadCx, out: &mut Out) -> shell::Result`: a command looks like `fn level(cx: &ThreadCx, out: &mut Out) -> shell::Result`. Its arguments come behind `out`
