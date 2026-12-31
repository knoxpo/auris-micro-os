//! What `auris` alone shows in a terminal: where you are, and what you can do there. It starts no
//! compiler and opens no port before something is chosen.

use console::style;

use crate::{
    commands,
    output::{Failure, print_error},
    project, prompt, ui,
};

/// Name, explanation and arguments of each choice.
type Item = (&'static str, &'static str, &'static [&'static str]);

const NEW: Item = ("new", "Create a project", &["new"]);
const DOCTOR: Item = ("doctor", "Check this computer", &["doctor"]);
const SETUP: Item = (
    "setup",
    "Install the compiler and tools for the ESP32",
    &["setup"],
);
const HELP: Item = ("help", "Show every command", &["help"]);
const DRIVER: Item = (
    "driver new",
    "Start a driver of your own",
    &["driver", "new"],
);
const OUTSIDE: &[Item] = &[NEW, DRIVER, SETUP, DOCTOR, HELP];
const INSIDE: &[Item] = &[
    (
        "flash and monitor",
        "Build, write it to the board, and show its output",
        &["flash", "--monitor"],
    ),
    (
        "build",
        "Compile and check the program, without a board",
        &["build"],
    ),
    (
        "monitor",
        "Restart the board and show its output",
        &["monitor"],
    ),
    (
        "monitor --screen",
        "The same on a full screen, to scroll, search and pause",
        &["monitor", "--screen"],
    ),
    (
        "shell",
        "Type commands to the program that runs on the board",
        &["shell"],
    ),
    (
        "board check",
        "Check what is wired to which pin",
        &["board", "check"],
    ),
    (
        "inspect pins",
        "Show which pins are used and which are free",
        &["inspect", "pins"],
    ),
    (
        "inspect memory",
        "Build, and show what takes the memory",
        &["inspect", "memory"],
    ),
    (
        "doctor",
        "Check this computer and this project",
        &["doctor"],
    ),
    SETUP,
    ("new", "Create another project", &["new"]),
    HELP,
];

pub fn run() -> Result<String, Failure> {
    let version = crate::version(false).replacen("auris ", "", 1);
    let name = style("Auris Micro OS").for_stderr().bold();
    print_error(&format!("{name} {version}"));
    let here = project::here()?;
    let folder = project::folder(&here);
    if let Some(folder) = folder {
        let name = style(project::name(folder)).for_stderr().bold();
        print_error(&match project::find(folder) {
            Ok(project) => {
                let (profile, board) = (project.files.profile_name(), &project.files.board_file);
                format!("Project {name}, profile {profile}, {board}")
            }
            Err(_) => format!(
                "Project {name}. {}",
                style("Its settings have a problem. Choose doctor to see it")
                    .for_stderr()
                    .yellow()
            ),
        });
    }
    print_error("");
    let items: Vec<_> = if folder.is_some() { INSIDE } else { OUTSIDE }
        .iter()
        .map(|(name, about, args)| (*args, (*name).to_owned(), (*about).to_owned()))
        .collect();
    let chosen = prompt::select("What do you want to do?", &items, None)?;
    let command = format!("$ {}", ui::command(chosen));
    print_error(&style(command).for_stderr().dim().to_string());
    let args: Vec<_> = chosen.iter().map(|arg| (*arg).to_owned()).collect();
    commands::run(&args, false)
}
