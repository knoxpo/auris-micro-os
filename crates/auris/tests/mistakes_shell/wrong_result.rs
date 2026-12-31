#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> u8 { 1 }
//~ error at `level(_: &ThreadCx, _: &mut Out) -> u8`: mismatched types
