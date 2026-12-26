//! The `auris` command. It runs on your computer and reaches a board only through a serial port.

mod board;
mod build;
mod doctor;
mod extras;
mod flash;
mod monitor;
mod new;
mod options;
mod output;
mod packages;
mod port;
mod program;
mod project;
mod report;
mod toolchain;

use std::{env, process::ExitCode};

use output::Failure;

const HELP: &str = "\
The command line of Auris Micro OS.

usage: auris new <name> --profile <ID> --target <ID> [options]
       auris build [--locked]
       auris flash [options]
       auris monitor [options]
       auris doctor [--port <PORT>]

`new` creates a project in a folder called <name>.

  --profile <ID>    flash budget: micro. The other profiles are planned
  --target <ID>     chip or module, such as esp32-wroom-32
  --board <ID>      known board, such as esp32-devkit-v1. Selects the target as well
  --os-path <DIR>   the copy of the Auris repository that this command was built from.
                    Needed until the first release

`build` compiles the project in the current folder and its bootloader, checks them, and
writes target/auris/flash.bin, which holds the first 1 MiB of flash. It reports how much
flash and memory they take, what is in the program and why, and also writes that to
target/auris/report.json.

  --locked          fail if Cargo.lock would change. For automatic builds

`flash` builds, writes the program and the bootloader to the board, and restarts it.
Calibration, factory data and settings on the board stay.

  --port <PORT>     the board's serial port. Without it, AURIS_PORT or the only USB adapter
  --no-build        write the result of the last build
  --dry-run         show what would be written and what stays. Does not open the port
  --monitor         show the output afterwards. Takes --seconds and --until too
  --locked          as for `build`

`monitor` restarts the board and shows its output until you press Ctrl-C.

  --port <PORT>     as for `flash`
  --no-reset        do not restart the board
  --seconds <N>     stop after this time
  --until <TEXT>    stop when the output contains this text. Fails if it never does

`doctor` checks the programs that Auris needs on this computer and, inside a project, its
settings and its Auris. Every problem comes with its fix. Changes nothing.

  --port <PORT>     check this board too, which restarts it. Without it, no port is opened

All commands:
  --json            print the result as JSON, and never ask. `monitor` prints one JSON object
                    per line of output, and one at the end

exit codes: 0 success, 1 failed, 2 wrong usage, 3 the board was not found or does not answer,
4 a budget is exceeded";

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
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(HELP.into());
    }
    match args.split_first() {
        Some((command, rest)) if command == "new" => new::run(rest, json),
        Some((command, rest)) if command == "build" => build::run(rest, json),
        Some((command, rest)) if command == "flash" => flash::run(rest, json),
        Some((command, rest)) if command == "monitor" => monitor::run(rest, json),
        Some((command, rest)) if command == "doctor" => doctor::run(rest, json),
        Some((command, _)) => Err(Failure::usage(format!(
            "there is no command {command}. The commands are new, build, flash, monitor and doctor. See auris --help"
        ))),
        None => Err(Failure::usage(
            "a command is missing, such as `auris new`. See auris --help",
        )),
    }
}
