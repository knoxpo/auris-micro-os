//! `auris flash`: writes a build to the board with espflash, and restarts the board only when
//! everything is in place.

use std::{ffi::OsStr, path::Path, time::Instant};

use auris_pack::Region;
use auris_shell::Kind;

use crate::{
    board,
    build::{self, Image, Wanted},
    clock,
    commands::Options,
    lock, log, monitor,
    output::{self, Failure, array, object, string},
    port,
    project::{self, Project},
    release_shell, start_key, toolchain, ui,
};

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let settings = monitor::settings(options)?;
    let dry_run = options.has("--dry-run");
    let only_with = ["--seconds", "--until", "--screen", "--save", "--log-texts"];
    if !options.has("--monitor") && only_with.iter().any(|name| options.has(name)) {
        return Err(Failure::usage(
            "--seconds, --until, --screen, --save and --log-texts need --monitor",
        ));
    }
    if options.has("--monitor") && dry_run {
        return Err(Failure::usage(
            "--dry-run writes nothing, so there is nothing to show with --monitor",
        ));
    }
    let (here, locked) = (project::here()?, options.has("--locked"));
    let project = match options.has("--no-build") {
        true => project::find(&here)?,
        false => project::find_to_build(&here, locked, options.has("--release"))?,
    };
    let port = match options.value("--port") {
        None if !dry_run => port::ask(),
        port => port::choose(port),
    };
    // Held until everything is written, so that no test of another terminal is cut in half.
    let mut held = None;
    if !dry_run {
        let port = port.as_ref().map_err(Failure::clone)?;
        // Before the build, which takes longer than finding this out. Whoever has the lock has
        // the port open too, and is waited for.
        if !lock::is_taken(port) {
            port::check_free(port)?;
        }
        held = Some(lock::take(port, "auris flash")?);
    }

    let signed_start = match (options.value("--signed-start"), &port) {
        (Some("on"), _) => Some(true),
        (Some("off"), _) => Some(false),
        (Some(other), _) => {
            return Err(Failure::usage(format!(
                "--signed-start is on or off, not {other}"
            )));
        }
        (None, Ok(port)) if !dry_run => Some(on_board(port, &project)?),
        (None, _) => None,
    };
    let locked = options.has("--locked");
    // With signed start, no program with an open shell may start.
    let release = options.has("--release") || signed_start == Some(true);
    let image = if options.has("--no-build") {
        let image = build::existing(locked, release)?;
        check_built(&image, signed_start)?;
        image
    } else {
        let (image, text, _) = build::build(Wanted {
            file: None,
            locked,
            json: false,
            signed_start,
            release,
        })?;
        if !json {
            output::print(&ui::result(&text));
        }
        image
    };
    let settings = settings.with_log_texts(image.folder.join(log::FOLDER));
    // Nobody has to hear about a switch that they never used.
    let tell = options.has("--signed-start") || start_key::exists(&image.name);
    if let (Ok(port), false) = (&port, dry_run) {
        let mut again = String::from("auris flash");
        if options.has("--release") {
            again += " --release";
        }
        if let Some(on) = signed_start.filter(|_| tell) {
            again += &format!(" --signed-start {}", on_off(on));
        }
        write_all(&image, port, &again, "hard-reset")?;
    }
    // With --monitor, the device asks for the time after its restart, and gets it.
    if let (Ok(port), true) = (&port, image.takes_time())
        && !dry_run
        && !options.has("--monitor")
    {
        clock::after_flash(port);
    }
    // `--monitor` can go on for hours, and only listens.
    drop(held);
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
            (
                "signed_start",
                signed_start.map_or("null".into(), |on| on.to_string()),
            ),
            ("release", image.release.to_string()),
            ("shell", string(release_shell::word(image.shell()))),
            (
                "open_shell",
                (image.shell() == Some(Kind::Open)).to_string(),
            ),
            ("dry_run", dry_run.to_string()),
            ("written", array(written.iter().map(region_json))),
            ("kept", array(kept.iter().map(region_json))),
            ("tools", image.tools.clone()),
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
        let signed_start = match (signed_start, image.signed_start()) {
            (Some(true), Some(id)) => format!(
                "\nSigned start is on. The bootloader starts only programs signed with start key {}",
                start_key::short(&id)
            ),
            (Some(false), _) if tell => "\nSigned start is off".into(),
            _ => String::new(),
        };
        let shell = release_shell::text(image.shell()).map_or(String::new(), |text| {
            format!("\nThe program has a shell, {text}")
        });
        let text = format!(
            "{first}\n{}\nKept\n{}{signed_start}{shell}",
            lines(&written),
            lines(&kept)
        );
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

/// Whether signed start is on in the bootloader of the board, so that no `auris flash` turns it off
/// unasked. It has to be on for the key of this project then.
pub fn on_board(port: &Path, project: &Project) -> Result<bool, Failure> {
    let layout = build::layout_of(project);
    let start = layout.bootloader.start;
    let bytes = board::read(
        port,
        start..start + layout.boot.sector_size,
        "Reading the board",
    )?;
    let name = project::name(&project.folder);
    let Some(there) = auris_pack::bootloader_start_key(&bytes) else {
        // A write that was stopped leaves nothing that says what it was before.
        if start_key::exists(&name) && !auris_pack::is_bootloader(&bytes) {
            return Err(Failure::failed(format!(
                "there is no Auris bootloader with a number on the board on {}, as on a new board or after a write that was stopped. So nothing says whether signed start was on. Nothing was written. Use `auris flash --signed-start on` or `auris flash --signed-start off`",
                port.display()
            )));
        }
        return Ok(false);
    };
    if start_key::of(&name)?.is_some_and(|key| key.id() == there) {
        return Ok(true);
    }
    Err(Failure::failed(format!(
        "signed start is on on the board on {}, with start key {}, which is not the key of {name} on this computer. Nothing was written. `auris flash --signed-start off` turns it off, and then every program starts",
        port.display(),
        start_key::short(&there)
    )))
}

/// The bootloader in an earlier build has signed start on or off. It has to be the right one.
fn check_built(image: &Image, signed_start: Option<bool>) -> Result<(), Failure> {
    let built = image.signed_start();
    let good = match signed_start {
        None => true,
        Some(false) => built.is_none(),
        Some(true) => {
            let key = start_key::of(&image.name)?;
            let key = key.ok_or_else(|| build::no_start_key(&image.name))?;
            built == Some(key.id())
        }
    };
    if good {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "the last build has signed start {}, and not {} with the key of {}. Leave out --no-build to build it again",
        on_off(built.is_some()),
        on_off(signed_start == Some(true)),
        image.name
    )))
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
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

/// `again` is the command for another try. `after` is what espflash does after the last part:
/// `hard-reset`, or `no-reset` if the caller restarts the board itself.
pub fn write_all(image: &Image, port: &Path, again: &str, after: &str) -> Result<(), Failure> {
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
        let after = if last { after } else { "no-reset" };
        let doing = format!("Writing {} of {}: {}", i + 1, written.len(), region.name);
        output::print_error(&doing);
        write(port, region.start, &file, after, &doing, again)?;
    }
    ui::took("Written", begin.elapsed());
    Ok(())
}

fn write(
    port: &Path,
    start: u32,
    file: &Path,
    after: &str,
    doing: &str,
    again: &str,
) -> Result<(), Failure> {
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
                "cannot write to the board on {}: {problem}. The program on it may be incomplete. Check the cable, hold the board's BOOT button if it has one, and run `{again}` again",
                port.display()
            )
        },
    )?;
    Ok(())
}
