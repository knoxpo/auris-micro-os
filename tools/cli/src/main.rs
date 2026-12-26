//! The `auris` command. It runs on your computer and never touches a board.

mod new;
mod output;

use std::{env, process::ExitCode};

use output::Failure;

const HELP: &str = "\
The command line of Auris Micro OS.

usage: auris new <name> --profile <ID> --target <ID> [options]

`new` creates a project in a folder called <name>.

  --profile <ID>    flash budget: micro. The other profiles are planned
  --target <ID>     chip or module, such as esp32-wroom-32
  --board <ID>      known board, such as esp32-devkit-v1. Selects the target as well
  --os-path <DIR>   the copy of the Auris repository that this command was built from.
                    Needed until the first release
  --json            print the result as JSON, and never ask

exit codes: 0 success, 1 failed, 2 wrong usage";

fn main() -> ExitCode {
    // Read first, so that it works in any place and wrong usage is reported as JSON too.
    let json = env::args_os().any(|arg| arg == "--json");
    let args = env::args_os()
        .skip(1)
        .filter(|arg| arg != "--json")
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
            output::print(&text);
            ExitCode::SUCCESS
        }
        Err(failure) => failure.report(json),
    }
}

/// Returns what to print.
fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(HELP.into());
    }
    match args.split_first() {
        Some((command, rest)) if command == "new" => new::run(rest, json),
        Some((command, _)) => Err(Failure::usage(format!(
            "there is no command {command}. The only one so far is `auris new`. See auris --help"
        ))),
        None => Err(Failure::usage(
            "a command is missing, such as `auris new`. See auris --help",
        )),
    }
}
