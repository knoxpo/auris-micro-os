#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
//~ error at `#[auris::command]`: this belongs on a function
struct Level;
