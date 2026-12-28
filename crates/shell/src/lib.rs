//! Commands on a running device, over a serial line that programs also print text on.
//!
//! There are two ways in, with the same commands. A program on the computer sends a [`Request`] in a
//! frame of `auris-link`, and gets one [`Reply`] or more. In any serial terminal, a person presses Enter
//! and gets a prompt. [`Shell`] does both.
//!
//! It knows no chip and no kernel. It asks a [`Device`], and hands out what to send. A program has commands of
//! its own in [`Commands`]. They get a value that this package only passes on, without its type. In a program, it
//! is the `ThreadCx` of the thread of the shell.
//!
//! **The shell is open to whoever has the cable.** So [`Shell::new`] leaves a mark in the program, and
//! `auris ota sign` refuses each program that has it. See [`is_in_image`].
#![no_std]
#![forbid(unsafe_code)]

mod commands;
mod mark;
mod message;
mod out;
mod program;
mod records;
mod shell;

pub use commands::{Activity, Device, NotChanged, Thread};
pub use mark::is_in_image;
pub use message::{
    BUFFER, MAX_FRAME, MAX_LINE, MAX_NAME, MAX_OUTPUT, Refusal, Reply, Request, State,
};
pub use out::Out;
pub use program::{
    App, Argument, Arguments, Command, Commands, Error, MAX_APP, MAX_COMMAND, Named, Result,
};
pub use records::latest_before;
pub use shell::Shell;
