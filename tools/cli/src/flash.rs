//! `auris flash`: writes a build to the board with espflash, and restarts the board only when
//! everything is in place.

use std::{ffi::OsStr, path::Path, time::Instant};

use auris_pack::Region;

use crate::{
    board,
    build::{self, Image},
    commands::Options,
    monitor,
    output::{self, Failure, array, object, string},
    port, project, toolchain, ui,
};

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let settings = monitor::settings(options)?;
    let dry_run = options.has("--dry-run");
    let only_with = ["--seconds", "--until", "--screen", "--save"];
    if !options.has("--monitor") && only_with.iter().any(|name| options.has(name)) {
        return Err(Failure::usage(
            "--seconds, --until, --screen and --save need --monitor",
        ));
    }
    if options.has("--monitor") && dry_run {
        return Err(Failure::usage(
            "--dry-run writes nothing, so there is nothing to show with --monitor",
        ));
    }
    project::find(&project::here()?)?;
    let port = match options.value("--port") {
        None if !dry_run => port::ask(),
        port => port::choose(port),
    };
    if !dry_run {
        // Before the build, which takes longer than finding this out.
        port::check_free(port.as_ref().map_err(Failure::clone)?)?;
    }

    let locked = options.has("--locked");
    let image = if options.has("--no-build") {
        build::existing(locked)?
    } else {
        let (image, text, _) = build::build(locked, false)?;
        if !json {
            output::print(&ui::result(&text));
        }
        image
    };
    if let (Ok(port), false) = (&port, dry_run) {
        write_all(&image, port)?;
    }
    let written = auris_pack::written(image.layout);
    let kept = auris_pack::kept(image.layout);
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
            ("written", array(written.iter().map(region_json))),
            ("kept", array(kept.iter().map(region_json))),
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
        let text = format!("{first}\n{}\nKept\n{}", lines(&written), lines(&kept));
        ui::result(&text)
    };
    match port {
        Ok(port) if options.has("--monitor") => {
            output::print(&text);
            monitor::show(&port, true, &settings, json)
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

fn region_json(region: &Region) -> String {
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
    let begin = Instant::now();
    let written = auris_pack::written(image.layout);
    for (i, region) in written.iter().enumerate() {
        let end = region.end.map_or(image.flash.len(), |end| end as usize);
        let file = image.folder.join(format!("write-{}.bin", i + 1));
        build::write(&file, &image.flash[region.start as usize..end])?;
        // Between the writes the board has the old bootloader and the new program, so it
        // must not start.
        let last = i + 1 == written.len();
        let after = if last { "hard-reset" } else { "no-reset" };
        let doing = format!("Writing {} of {}: {}", i + 1, written.len(), region.name);
        output::print_error(&doing);
        write(port, region.start, &file, after, &doing)?;
    }
    ui::took("Written", begin.elapsed());
    Ok(())
}

fn write(port: &Path, start: u32, file: &Path, after: &str, doing: &str) -> Result<(), Failure> {
    let start = format!("{start:#x}");
    board::run(
        port,
        after,
        &[
            OsStr::new("write-bin"),
            OsStr::new(&start),
            file.as_os_str(),
        ],
        doing,
        |problem| {
            format!(
                "cannot write to the board on {}: {problem}. The program on it may be incomplete. Check the cable, hold the board's BOOT button if it has one, and run `auris flash` again",
                port.display()
            )
        },
    )?;
    Ok(())
}
