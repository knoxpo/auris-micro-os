//! Two apps in one program, each in a file of its own, with its thread and its commands. Both have a command
//! `level`, and each runs its own. It needs nothing wired to the board: both only pretend.
//!
//! ```text
//! auris shell "lights level 40"
//! auris shell "level 40" --app lights
//! auris shell --app heater
//! ```
#![no_std]
#![no_main]

mod heater;
mod lights;

use auris::{
    ThreadCx,
    shell::{self, Access},
};

/// The shell is open to whoever has the cable, so this is only for development.
const ACCESS: Access = Access {
    product: env!("CARGO_PKG_NAME"),
    // The keys for the shell of a release.
    keys: &[],
};

#[auris::main(priority = 2, stack = shell::STACK, threads = [lights::run, heater::run])]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS, shell::apps![lights::SHELL, heater::SHELL])
}
