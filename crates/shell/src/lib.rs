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
//! **[`Shell`] is open to whoever has the cable.** So it leaves a mark in the program, and `auris` refuses to
//! make a release of it. See [`kind_in_image`]. A release has a [`SignedShell`] or none. That one runs only what
//! the owner of a key has signed, and has no prompt. No outside expert has reviewed it.
#![no_std]
#![forbid(unsafe_code)]

mod access;
mod commands;
mod mark;
mod message;
mod out;
mod program;
mod records;
mod shell;
mod signed;
mod sleep;
pub mod tree;

pub use access::Access;
pub use commands::{Activity, Device, Groups, NEVER_SLEEPS, NotChanged, Thread};
pub use mark::{Kind, kind_in_image, leave_without_key};
pub use message::{
    ADDRESS_LEN, BUFFER, MAX_FRAME, MAX_LINE, MAX_NAME, MAX_OUTPUT, PUBLIC_KEY_LEN, RANDOM_LEN,
    Refusal, Reply, Request, SIGNATURE_LEN, SIGNED_BUFFER, State,
};
pub use out::Out;
pub use program::{
    App, Argument, Arguments, Command, Commands, Error, MAX_APP, MAX_COMMAND, Named, Result,
};
pub use records::latest_before;
pub use shell::Shell;
pub use signed::{Guard, LONGEST_SESSION, MAX_TO_SIGN, SignedShell, ToSign};
pub use sleep::{LastUse, Sleep, power, unused};
