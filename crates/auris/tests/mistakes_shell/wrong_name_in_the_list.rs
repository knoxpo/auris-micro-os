#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

pub static COMMANDS: &shell::Commands = shell::commands![level];
//~ error at `level`: cannot find type `level` in this scope
