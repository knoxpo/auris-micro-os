//! Reaches the board through espflash.

use std::{
    env,
    ffi::OsStr,
    fs,
    ops::Range,
    path::Path,
    process::{self, Command, Output, Stdio},
};

use crate::{
    output::{self, Failure},
    port, toolchain, ui,
};

/// The USB link sometimes breaks.
const TRIES: u32 = 3;
const BAUD: &str = "460800";

/// Runs an espflash command that contacts the board. `args` starts with its name, and `after`
/// says whether the board restarts at the end. `lost` makes the message for a board that does
/// not answer, from what espflash said. `doing` is for the spinner. Files in `args` need their
/// whole path.
pub fn run(
    port: &Path,
    after: &str,
    args: &[&OsStr],
    doing: &str,
    lost: impl Fn(&str) -> String,
) -> Result<Output, Failure> {
    let espflash = toolchain::check_espflash()?;
    let mut problem = String::new();
    for attempt in 1..=TRIES {
        let mut command = Command::new(espflash);
        // It also reads settings from the folder it runs in. There are none in this one.
        command.current_dir("/");
        command.args(&args[..1]);
        command.args(["--skip-update-check", "--non-interactive"]);
        command.args(["--chip", "esp32", "--baud", BAUD, "--after", after]);
        command.arg("--port").arg(port);
        let busy = ui::Busy::new(doing);
        let output = command
            .args(&args[1..])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| toolchain::no_start("espflash", &e))?;
        // Gone before any message.
        drop(busy);
        if output.status.success() {
            return Ok(output);
        }
        problem = reason(&String::from_utf8_lossy(&output.stderr));
        if problem.contains("does not match the detected chip") {
            return Err(Failure::failed(format!(
                "the board on {} is not an ESP32: {problem}",
                port.display()
            )));
        }
        if cfg!(target_os = "linux") && problem.contains("Permission denied") {
            return Err(port::not_allowed(port));
        }
        // Another program opened the port after the check, or there is no `lsof`. The second
        // text is from Windows.
        if problem.contains("Device or resource busy") || problem.contains("Access is denied") {
            return Err(port::in_use(port, "another program"));
        }
        output::print_error(&format!("try {attempt} of {TRIES} failed: {problem}"));
    }
    Err(Failure::device(lost(&problem)))
}

/// Reads a part of the flash, and restarts the board. `doing` is for the spinner.
pub fn read(port: &Path, part: Range<u32>, doing: &str) -> Result<Vec<u8>, Failure> {
    read_through(&env::temp_dir(), port, part, doing)
}

/// The same, but what it reads is for a moment in a file in this folder.
pub fn read_through(
    folder: &Path,
    port: &Path,
    part: Range<u32>,
    doing: &str,
) -> Result<Vec<u8>, Failure> {
    let file = folder.join(format!("auris-read-{}.bin", process::id()));
    let (start, size) = (
        format!("{:#x}", part.start),
        format!("{:#x}", part.end - part.start),
    );
    let args = [
        OsStr::new("read-flash"),
        OsStr::new(&start),
        OsStr::new(&size),
        file.as_os_str(),
    ];
    let result = run(port, "hard-reset", &args, doing, |problem| {
        format!(
            "cannot read from the board on {}: {problem}. Check the cable, hold the board's BOOT button if it has one, and try again",
            port.display()
        )
    });
    let bytes = fs::read(&file);
    let _ = fs::remove_file(&file);
    result?;
    bytes.map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))
}

/// The lines that matter in an error of espflash, which breaks long lines, such as
///
///       × Chip provided with `-c/--chip` (esp32) does not match the detected chip
///       │ (esp32c3)
///       ╰─▶ A cause, if there is one
///       help: Ensure that the correct chip is selected
fn reason(output: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for line in output.lines() {
        if let Some((_, text)) = line.split_once("× ").or(line.split_once("─▶ ")) {
            parts.push(text.trim().into());
        } else if let Some(part) = parts.last_mut() {
            let rest = line.trim().trim_start_matches('│').trim();
            if rest.is_empty() || rest.starts_with("help:") {
                break;
            }
            *part += " ";
            *part += rest;
        }
    }
    if parts.is_empty() {
        return output.trim().to_owned();
    }
    parts.join(": ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_short() {
        let output = "[2026 WARN ] Monitor options\nError:   × Error while connecting to device\n  ╰─▶ No such file or directory (os error 2)\n\n  help: x\n";
        assert_eq!(
            reason(output),
            "Error while connecting to device: No such file or directory (os error 2)"
        );
        // From espflash 4.7.0.
        let output = "[2026 INFO ] Connecting...\nError: espflash::chip_mismatch\n\n  × Chip provided with `-c/--chip` (esp32c3) does not match the detected chip\n  │ (esp32)\n  help: Ensure that the correct chip is selected, or remove the `-c/--chip`\n        option to autodetect the chip\n";
        assert_eq!(
            reason(output),
            "Chip provided with `-c/--chip` (esp32c3) does not match the detected chip (esp32)"
        );
        assert_eq!(reason("killed\n"), "killed");
    }
}
