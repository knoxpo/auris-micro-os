//! The built-in commands, and what they ask the device.

use core::fmt::{self, Write};

use crate::{
    message::{Refusal, State},
    out::Out,
};

/// What the commands need to know. The port to a chip answers.
pub trait Device {
    /// The version that runs. None if flash does not say it.
    fn version(&mut self) -> Option<([u16; 3], State)>;
    /// Calls `each` for every thread, with its number.
    fn threads(&mut self, each: &mut dyn FnMut(usize, Thread));
}

pub struct Thread {
    pub name: &'static str,
    /// The one in force.
    pub priority: u8,
    pub activity: Activity,
    /// The most stack that it has ever used.
    pub stack_used: usize,
    pub stack_size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Running,
    /// Has something to do, and waits for its turn.
    Ready,
    /// Waits for time or for an event.
    Waiting,
}

pub struct Command {
    pub name: &'static str,
    pub help: &'static str,
    /// The first argument is the name of the program.
    pub run: fn(&str, &mut dyn Device, &mut Out) -> Result<(), &'static str>,
}

pub const BUILT_IN: [Command; 3] = [
    Command {
        name: "help",
        help: "Lists the commands",
        run: help,
    },
    Command {
        name: "threads",
        help: "Lists the threads, and how deep their stacks went",
        run: threads,
    },
    Command {
        name: "version",
        help: "Says which version runs, and if it is on trial",
        run: version,
    },
];

/// The command that this line runs. Its name and its arguments have to be exact.
pub fn find(line: &str) -> Result<&'static Command, Refusal> {
    // As bytes, because searching in text takes more code.
    let line = line.as_bytes().trim_ascii();
    let end = line.iter().position(|&byte| byte == b' ');
    let name = &line[..end.unwrap_or(line.len())];
    let command = BUILT_IN.iter().find(|c| c.name.as_bytes() == name);
    match (command, end) {
        (None, _) => Err(Refusal::Unknown),
        (Some(command), None) => Ok(command),
        (Some(_), Some(_)) => Err(Refusal::Arguments),
    }
}

fn help(_: &str, _: &mut dyn Device, out: &mut Out) -> Result<(), &'static str> {
    for Command { name, help, .. } in &BUILT_IN {
        // `Out` takes everything.
        let _ = writeln!(out, "{name:<8} {help}");
    }
    Ok(())
}

fn threads(_: &str, device: &mut dyn Device, out: &mut Out) -> Result<(), &'static str> {
    let _ = writeln!(
        out,
        " #  NAME              PRIORITY  STATE    MOST STACK USED"
    );
    device.threads(&mut |number, thread| {
        let activity = match thread.activity {
            Activity::Running => "running",
            Activity::Ready => "ready",
            Activity::Waiting => "waiting",
        };
        let _ = writeln!(
            out,
            "{number:>2}  {:<16}  {:>8}  {activity:<7}  {} of {}",
            thread.name,
            thread.priority,
            Bytes(thread.stack_used),
            Bytes(thread.stack_size),
        );
    });
    Ok(())
}

/// With a comma for the thousands.
struct Bytes(usize);

impl fmt::Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (self.0 / 1000, self.0 % 1000) {
            (0, rest) => write!(f, "{rest}"),
            (thousands, rest) => write!(f, "{thousands},{rest:03}"),
        }
    }
}

fn version(name: &str, device: &mut dyn Device, out: &mut Out) -> Result<(), &'static str> {
    let ([major, minor, patch], state) = device
        .version()
        .ok_or("flash does not say which version this is")?;
    let state = match state {
        State::Confirmed => ", confirmed",
        State::OnTrial => ", on trial",
        State::Unknown => "",
    };
    let _ = writeln!(out, "{name} {major}.{minor}.{patch}{state}");
    Ok(())
}
