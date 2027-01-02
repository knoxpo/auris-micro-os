//! The `auris` command. It runs on your computer and reaches a board only through a serial port.

mod add;
mod board;
mod build;
mod choice;
mod clock;
mod commands;
mod compiler;
mod completion;
mod crashes;
mod device_crate;
mod doctor;
mod driver;
mod emulator;
mod explain;
mod extras;
mod flash;
mod frames;
mod full_screen;
mod inspect;
mod links;
mod lock;
mod log;
mod marketplace;
mod menu;
mod monitor;
mod new;
mod ota;
mod output;
mod packages;
mod port;
mod program;
mod project;
mod prompt;
mod provision;
mod publish;
mod recover;
mod release_shell;
mod report;
mod serial;
mod setup;
mod shell;
mod sources;
mod start_key;
mod testing;
mod toolchain;
mod tools;
mod ui;
mod wiring;

use std::{env, process::ExitCode};

use output::{Failure, object, string};

/// Set by scripts/release.py. Any other build is one from source, which works only with the copy
/// of the repository that it came from.
pub const IS_RELEASE: bool = match option_env!("AURIS_RELEASE") {
    Some(version) => !version.is_empty(),
    None => false,
};

fn main() -> ExitCode {
    if let Some(done) = compiler::run() {
        return done;
    }
    let words: Vec<_> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    if let [first, words @ ..] = words.as_slice()
        && first == "__complete"
    {
        completion::complete(words);
        return ExitCode::SUCCESS;
    }
    // Read first, so that it works in any place and wrong usage is reported as JSON too.
    let json = env::args_os().any(|arg| arg == "--json");
    if json {
        ui::turn_off();
    }
    if json || env::args_os().any(|arg| arg == "--no-input") {
        prompt::turn_off();
    }
    let args = env::args_os()
        .skip(1)
        .filter(|arg| arg != "--json" && arg != "--no-input")
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>();
    let result = match &args {
        Err(arg) => Err(Failure::usage(format!(
            "{} is not valid UTF-8 text",
            arg.display()
        ))),
        Ok(args) => run(args, json),
    };
    match result {
        Ok(text) => {
            if !text.is_empty() {
                output::print(&text);
            }
            ExitCode::SUCCESS
        }
        Err(failure) => failure.report(json),
    }
}

/// Returns what to print.
fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let Some(name) = args.first() else {
        if prompt::allowed() {
            return menu::run();
        }
        return Err(
            Failure::usage("a command is missing, such as `auris new`. See auris --help")
                .with_list(format!("The commands are:\n{}", commands::list())),
        );
    };
    if name == "--version" || name == "-V" {
        return Ok(version(json));
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(commands::help_for(args));
    }
    commands::run(args, json)
}

fn version(json: bool) -> String {
    let version = env!("CARGO_PKG_VERSION");
    if json {
        return object(&[
            ("ok", "true".into()),
            ("version", string(version)),
            ("release", IS_RELEASE.to_string()),
        ]);
    }
    let source = " (built from source, not a release)";
    format!("auris {version}{}", if IS_RELEASE { "" } else { source })
}
