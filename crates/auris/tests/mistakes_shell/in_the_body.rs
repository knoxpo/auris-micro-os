#![no_main]
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn level(_: &ThreadCx, _: &mut Out) -> shell::Result {
    percent
    //~ error at `percent`: cannot find value `percent` in this scope
}
