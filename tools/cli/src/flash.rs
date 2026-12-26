//! `auris flash`: writes a build to the board with espflash, and restarts the board only when
//! everything is in place.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use auris_pack::{KEPT, Region, WRITTEN};

use crate::{
    build::{self, Image},
    monitor,
    options::Options,
    output::{self, Failure, array, object, string},
    port, project, toolchain,
};

/// The USB link sometimes breaks during a write.
const TRIES: u32 = 3;
const BAUD: &str = "460800";

/// Returns what to print.
pub fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let options = Options::parse(
        "flash",
        args,
        &["--port", "--seconds", "--until"],
        &["--no-build", "--dry-run", "--monitor", "--locked"],
    )?;
    let limits = monitor::limits(&options)?;
    let dry_run = options.has("--dry-run");
    if !options.has("--monitor") && (options.has("--seconds") || options.has("--until")) {
        return Err(Failure::usage("--seconds and --until need --monitor"));
    }
    if options.has("--monitor") && dry_run {
        return Err(Failure::usage(
            "--dry-run writes nothing, so there is nothing to show with --monitor",
        ));
    }
    project::find(&project::here()?)?;
    let port = port::choose(options.value("--port"));
    if !dry_run {
        // Before the build, which takes longer than finding this out.
        port::check_free(port.as_ref().map_err(Failure::clone)?)?;
    }

    let locked = options.has("--locked");
    let image = if options.has("--no-build") {
        build::existing(locked)?
    } else {
        let (image, text) = build::build(locked, false)?;
        if !json {
            output::print(&text);
        }
        image
    };
    if let (Ok(port), false) = (&port, dry_run) {
        write_all(&image, port)?;
    }
    let text = if json {
        let null = || "null".to_owned();
        let (port, problem) = match &port {
            Ok(port) => (string(&port.display().to_string()), null()),
            Err(problem) => (null(), string(problem.message())),
        };
        object(&[
            ("ok", "true".into()),
            ("name", string(&image.name)),
            ("version", string(&image.version)),
            ("port", port),
            ("port_problem", problem),
            ("dry_run", dry_run.to_string()),
            ("written", array(WRITTEN.map(region_json))),
            ("kept", array(KEPT.map(region_json))),
        ])
    } else {
        let (name, version) = (&image.name, &image.version);
        let first = match &port {
            Ok(port) if dry_run => format!(
                "Dry run. This would write {name} {version} to {}, in this order",
                port.display()
            ),
            Ok(port) => format!(
                "Wrote {name} {version} to {} and restarted the board",
                port.display()
            ),
            Err(problem) => format!(
                "Dry run. This would write {name} {version}, in this order, but {}",
                problem.message()
            ),
        };
        format!("{first}\n{}\nKept\n{}", lines(&WRITTEN), lines(&KEPT))
    };
    match port {
        Ok(port) if options.has("--monitor") => {
            output::print(&text);
            monitor::show(&port, true, &limits, json)
        }
        _ => Ok(text),
    }
}

fn lines(regions: &[Region]) -> String {
    let lines: Vec<_> = regions
        .iter()
        .map(|r| {
            let end = r.end.map_or("end".into(), |end| format!("{end:#08x}"));
            format!("  {:#08x} to {end:<8}  {}", r.start, r.name)
        })
        .collect();
    lines.join("\n")
}

fn region_json(region: Region) -> String {
    object(&[
        ("name", string(region.name)),
        ("start", region.start.to_string()),
        (
            "end",
            region.end.map_or("null".into(), |end| end.to_string()),
        ),
    ])
}

fn write_all(image: &Image, port: &Path) -> Result<(), Failure> {
    toolchain::check_espflash()?;
    // Someone may have opened it during the build.
    port::check_free(port)?;
    for (i, region) in WRITTEN.into_iter().enumerate() {
        let end = region.end.map_or(image.flash.len(), |end| end as usize);
        let file = image.folder.join(format!("write-{}.bin", i + 1));
        build::write(&file, &image.flash[region.start as usize..end])?;
        // Between the writes the board has the old bootloader and the new program, so it
        // must not start.
        let last = i + 1 == WRITTEN.len();
        let after = if last { "hard-reset" } else { "no-reset" };
        output::print_error(&format!(
            "Writing {} of {}: {}",
            i + 1,
            WRITTEN.len(),
            region.name
        ));
        write(port, region.start, &file, after)?;
    }
    Ok(())
}

fn write(port: &Path, start: u32, file: &Path, after: &str) -> Result<(), Failure> {
    let mut problem = String::new();
    for attempt in 1..=TRIES {
        let mut command = Command::new("espflash");
        // It also reads settings from the folder it runs in. There are none in this one.
        command.current_dir(file.parent().unwrap_or(Path::new(".")));
        command.args(["write-bin", "--skip-update-check", "--non-interactive"]);
        command.args(["--chip", "esp32", "--baud", BAUD, "--after", after]);
        command.arg("--port").arg(port);
        let output = command
            .arg(format!("{start:#x}"))
            .arg(file)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| toolchain::no_start("espflash", &e))?;
        if output.status.success() {
            return Ok(());
        }
        problem = reason(&String::from_utf8_lossy(&output.stderr));
        if problem.contains("does not match the detected chip") {
            return Err(Failure::failed(format!(
                "the board on {} is not an ESP32: {problem}",
                port.display()
            )));
        }
        // Another program opened the port after the check, or there is no `lsof`.
        if problem.contains("Device or resource busy") {
            return Err(port::in_use(port, "another program"));
        }
        output::print_error(&format!("try {attempt} of {TRIES} failed: {problem}"));
    }
    Err(Failure::device(format!(
        "cannot write to the board on {}: {problem}. The program on it may be incomplete. Check the cable, hold the board's BOOT button if it has one, and run `auris flash` again",
        port.display()
    )))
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
