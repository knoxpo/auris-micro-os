#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(out: &mut Out, percent: u8) -> shell::Result { todo!() }
//~ error at `fn level(out: &mut Out, percent: u8) -> shell::Result`: a command looks like `fn level(cx: &ThreadCx, out: &mut Out) -> shell::Result`. Its arguments come behind `out`
