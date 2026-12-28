//! A program with commands of its own, compiled for this computer, behind the shell of the device.
#![deny(warnings)]

use std::sync::{Mutex, MutexGuard};

use auris::{
    ThreadCx,
    shell::{self, Commands, Out},
};
use auris_link::Reader;
use auris_shell::{BUFFER, Device, NotChanged, Shell, State, Thread};

/// What ran.
static RAN: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The tests use the same list.
static ALONE: Mutex<()> = Mutex::new(());

fn note(text: String) -> shell::Result {
    RAN.lock().unwrap().push(text);
    Ok(())
}

mod lights {
    use core::fmt::Write;

    use super::*;

    pub static SHELL: shell::App = shell::app!("lights", [level, deeper::scene, r#loop, chosen]);

    /// Sets the brightness,
    /// 0 to 100.
    ///
    /// This is no part of the help.
    #[auris::command]
    fn level(_: &ThreadCx, out: &mut Out, percent: u8) -> shell::Result {
        if percent > 100 {
            return Err("0 to 100".into());
        }
        writeln!(out, "brightness is {percent}")?;
        note(format!("lights {percent}"))
    }

    pub mod deeper {
        use super::*;

        // Without a comment, there is no help. The names are those that the decorator uses too.
        #[auris::command]
        pub(in super::super) fn scene(
            cx: &auris::ThreadCx,
            out: &mut auris::shell::Out<'_>,
            line: &str,
            _given: bool,
            mut argument_0: i64,
        ) -> Result<(), shell::Error> {
            let _ = (cx, out);
            argument_0 += 1;
            note(format!("scene {line:?} {_given} {argument_0}"))
        }
    }

    /// Has the name of a Rust word
    #[auris::command]
    fn r#loop(_: &ThreadCx, _: &mut Out, r#type: usize) -> shell::Result {
        note(format!("loop {type}", type = r#type))
    }

    #[auris::command]
    #[cfg(test)]
    fn chosen(_: &ThreadCx, _: &mut Out) -> shell::Result {
        note("chosen".into())
    }
    // Neither this function nor its type may be left, or there would be two of them.
    #[auris::command]
    #[cfg(not(test))]
    fn chosen(_: &ThreadCx, _: &mut Out) -> shell::Result {
        note("wrong".into())
    }
}

mod heater {
    use super::*;

    pub static SHELL: shell::App = shell::app!("heater", [level]);

    /// Sets the temperature
    #[auris::command]
    fn level(_: &ThreadCx, _: &mut Out, degrees: u8) -> shell::Result {
        note(format!("heater {degrees}"))
    }
}

struct Chip;

impl Device for Chip {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        None
    }
    fn uptime(&mut self) -> u64 {
        0
    }
    fn threads(&mut self, _: &mut dyn FnMut(usize, Thread)) {}
    fn crash(&mut self, _: u32) -> Option<auris_crash::Record> {
        None
    }
    fn set_priority(&mut self, _: u8, _: u8) -> Result<&'static str, NotChanged> {
        Err(NotChanged::NoThread)
    }
    fn stop(&mut self) {}
    fn restart(&mut self) {}
}

/// Types these lines, and returns what the device shows and what ran.
fn type_in(commands: &'static Commands, lines: &str) -> (String, Vec<String>) {
    let _alone: MutexGuard<_> = ALONE.lock().unwrap_or_else(|error| error.into_inner());
    RAN.lock().unwrap().clear();
    // SAFETY: no command does anything with it.
    let cx = unsafe { ThreadCx::new() };
    let mut reader = Reader::<BUFFER>::new();
    let mut shell = Shell::new("lamp", commands);
    let mut shown = Vec::new();
    for byte in format!("\r{lines}\r").bytes() {
        if let Some(input) = reader.take(byte) {
            shell.take(&input, &cx, &mut Chip, &mut |bytes| shown.extend(bytes));
        }
    }
    let ran = RAN.lock().unwrap().clone();
    (String::from_utf8(shown).unwrap(), ran)
}

#[test]
fn each_app_runs_its_own_command() {
    let apps = shell::apps![lights::SHELL, heater::SHELL];
    let (shown, ran) = type_in(
        apps,
        "lights level 40\rheater level 60\rlights scene \"a b\" true -3\rlights loop 7\rlights chosen",
    );
    let expected = [
        "lights 40",
        "heater 60",
        "scene \"a b\" true -2",
        "loop 7",
        "chosen",
    ];
    assert_eq!(ran, expected);
    assert!(shown.contains("\r\nbrightness is 40\r\n"), "{shown}");

    let (shown, ran) = type_in(apps, "lights level 200\rlights level 300\rlevel 1");
    assert_eq!(ran, [""; 0]);
    for problem in [
        "0 to 100",
        "does not take these arguments",
        "no such command",
    ] {
        assert!(shown.contains(problem), "{problem} is not in {shown}");
    }
}

#[test]
fn the_help_comes_from_the_function() {
    let apps = shell::apps![lights::SHELL, heater::SHELL];
    let (shown, _) = type_in(apps, "help lights");
    let expected = "\
level <percent>              Sets the brightness, 0 to 100.
scene <line> <given: true or false> <argument_0>  \n\
loop <type>                  Has the name of a Rust word
chosen                       \n";
    let expected = expected.replace('\n', "\r\n");
    assert!(shown.contains(&expected), "{shown:?} and not {expected:?}");
}

/// Sets something
#[auris::command]
pub fn level(_: &ThreadCx, _: &mut Out, percent: u8) -> shell::Result {
    note(format!("at {percent}"))
}

#[test]
fn a_program_can_be_one_app() {
    let (shown, ran) = type_in(shell::commands![level], "level 5\rhelp");
    assert_eq!(ran, ["at 5"]);
    assert!(shown.contains("\r\nlevel <percent>              Sets something\r\n"));
    const COMMANDS: &Commands = shell::commands![self::level,];
    assert_eq!(type_in(COMMANDS, "level 6").1, ["at 6"]);
    // The function stays a function.
    // SAFETY: nothing uses it.
    let _ = |out: &mut Out| level(&unsafe { ThreadCx::new() }, out, 1);

    let (shown, ran) = type_in(shell::commands![], "level 5");
    assert_eq!(ran, [""; 0]);
    assert!(shown.contains("no such command"));
}
