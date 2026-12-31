//! `auris doctor`: checks everything that the other commands need, and says how to fix what is
//! wrong. The rules themselves are in the modules that `build` and `flash` use.

use std::{
    env,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process,
};

use auris_board::{TARGETS, Target, flash_kib};
use serde_json::Value;

use crate::{
    IS_RELEASE, board,
    choice::{self, Choice, Tool},
    commands::Options,
    output::{self, Failure, array, object, string},
    packages::Packages,
    port, project,
    toolchain::{self, Compiler, version, with_gcc},
};

const RUSTUP: &str = "rustup";
const COMPILER: &str = "ESP32 compiler";
const PLAIN_CARGO: &str = "plain Cargo";
const SOURCE: &str = "Auris source";
const RELEASE: &str = "Auris release";
const ESPFLASH: &str = "espflash";
const SETTINGS: &str = "project settings";
const BOARD: &str = "board";

/// The results so far. As text, each is printed as soon as it is there.
struct Report {
    json: bool,
    checks: Vec<String>,
    failed: Vec<&'static str>,
    no_board: bool,
}

impl Report {
    fn new(json: bool) -> Self {
        Self {
            json,
            checks: Vec::new(),
            failed: Vec::new(),
            no_board: false,
        }
    }

    fn failure(self) -> Failure {
        let message = format!("problems found with: {}", self.failed.join(", "));
        let failure = if self.no_board {
            Failure::device(message)
        } else {
            Failure::failed(message)
        };
        failure.with_field("checks", array(self.checks))
    }

    fn line(&mut self, state: &str, name: &'static str, message: &str) {
        let message = without_secrets(message);
        if !self.json {
            output::print(format!("{state:<8} {name:<17} {message}").trim_end());
        }
        self.checks.push(object(&[
            ("name", string(name)),
            ("state", string(&state.to_lowercase())),
            ("message", string(&message)),
        ]));
    }

    /// Returns the value if the check passed.
    fn add<T>(
        &mut self,
        name: &'static str,
        result: Result<T, Failure>,
        message: impl FnOnce(&T) -> String,
    ) -> Option<T> {
        match result {
            Ok(value) => {
                self.line("ok", name, &message(&value));
                Some(value)
            }
            Err(failure) => {
                self.line("FAILED", name, failure.message());
                self.failed.push(name);
                self.no_board |= failure.is_device();
                None
            }
        }
    }

    fn skip(&mut self, name: &'static str, needed: &str) {
        self.line("skipped", name, &format!("fix {needed} first"));
    }
}

/// Checks the programs, and returns whether the compiler and espflash are fine.
fn check_computer(report: &mut Report) -> (bool, bool) {
    let rustup = report.add(RUSTUP, toolchain::check_rustup(), |_| String::new());
    let compiler = if rustup.is_some() {
        if !IS_RELEASE {
            let rust = toolchain::check_host_rust();
            report.add("Rust", rust, |_| version("RUST_VERSION").into());
        }
        let compiler = toolchain::check_compiler();
        report.add(COMPILER, compiler, |found| {
            chosen(&found.number, Tool::Compiler)
        })
    } else {
        if !IS_RELEASE {
            report.skip("Rust", RUSTUP);
        }
        report.skip(COMPILER, RUSTUP);
        None
    };
    match compiler {
        Some(_) => {
            report.add("ESP32 linker", toolchain::find_linker(), |gcc| {
                format!("GCC {}", gcc.version)
            });
        }
        None => report.skip("ESP32 linker", COMPILER),
    }
    let espflash = report.add(ESPFLASH, toolchain::espflash(), |found| {
        chosen(&found.number, Tool::Espflash)
    });
    report.add("C linker", toolchain::check_c_linker(), |_| String::new());
    (compiler.is_some(), espflash.is_some())
}

/// The version, who chose it, and what the choice of this computer replaces.
fn chosen(number: &str, tool: Tool) -> String {
    let Ok(choice) = choice::here(tool) else {
        return number.into();
    };
    let Choice { by, pinned, .. } = choice;
    let mut text = format!("{number}, {}", choice.who());
    if by.is_override() {
        let pinned = with_gcc(pinned.number().unwrap_or_default(), pinned.gcc());
        text += &format!(". Without this choice it is {pinned}");
    }
    text
}

/// Cargo without `auris`, and with it an editor, asks rustup for the compiler. That can be another
/// one, which is no problem for `auris`.
fn check_plain_cargo(report: &mut Report, folder: &Path, compiler: &Compiler) {
    match toolchain::plain_cargo(folder) {
        Ok(found) if choice::real(&found) == choice::real(&compiler.sysroot) => {
            report.line("ok", PLAIN_CARGO, "uses the same compiler");
        }
        Ok(_) => {
            let id = Tool::Compiler.id();
            let hint = match choice::here(Tool::Compiler) {
                Ok(choice) if choice.by.is_override() => format!(
                    "`auris tools use {id}@{}` sets it for this project too",
                    choice.wanted.text()
                ),
                _ => {
                    "`auris tools use --pin` writes the one of this Auris release into the project"
                        .into()
                }
            };
            let text = format!("uses another compiler than `auris` here. {hint}");
            report.line("note", PLAIN_CARGO, &text);
        }
        Err(said) => {
            // `setup` makes only names with a version, so it cannot help a project that asks for another one.
            let hint = match choice::here(Tool::Compiler) {
                Ok(choice) if choice::is_pinned(folder) => match choice.by.is_override() {
                    true => format!(
                        "`auris setup {}@{}` makes the name for it",
                        Tool::Compiler.id(),
                        choice.pinned.text()
                    ),
                    false => "`auris setup` makes the name for it".into(),
                },
                _ => {
                    "`auris tools use --pin` writes the one of this Auris release into the project"
                        .into()
                }
            };
            let text = format!("finds no compiler here: {said}. {hint}");
            report.line("note", PLAIN_CARGO, &text);
        }
    }
}

/// Checks only the programs.
pub fn after_setup(json: bool) -> Result<(), Failure> {
    let mut report = Report::new(json);
    check_computer(&mut report);
    if report.failed.is_empty() {
        return Ok(());
    }
    Err(report.failure())
}

/// Returns what to print at the end.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let here = project::here()?;
    let mut report = Report::new(json);
    let (compiler, espflash) = check_computer(&mut report);

    // Outside a project, the board is compared with the only target there is.
    let (id, file) = TARGETS[0];
    let mut target = Target::read(id, file).ok();
    if let Some(folder) = project::folder(&here) {
        let project = report.add(SETTINGS, project::find(&here), |p| {
            format!("profile {}, target {}", p.files.profile_name(), p.target())
        });
        target = project.map(|p| p.files.target);
        if let (true, Ok(compiler)) = (compiler, toolchain::check_compiler()) {
            check_plain_cargo(&mut report, folder, compiler);
            check_auris(&mut report, folder);
        } else {
            report.skip(SOURCE, COMPILER);
            report.skip(RELEASE, COMPILER);
        }
    }

    if let Some(port) = options.value("--port") {
        match (espflash, target) {
            (false, _) => report.skip(BOARD, ESPFLASH),
            (_, None) => report.skip(BOARD, SETTINGS),
            (_, Some(target)) => check_board(&mut report, port, &target),
        }
    }

    let adapters = port::adapters();
    if !json {
        let hint = if options.has("--port") {
            ""
        } else {
            ". No board was contacted. To check one, which restarts it, add --port"
        };
        output::print(&format!("USB adapters: {}{hint}", port::list(&adapters)));
    }
    let ports = adapters.iter().map(|p| string(&p.display().to_string()));
    let ports = ("adapters", array(ports));
    if report.failed.is_empty() {
        let fields = [
            ("ok", "true".into()),
            ("checks", array(report.checks)),
            ports,
        ];
        return Ok(if json {
            object(&fields)
        } else {
            "No problems found".into()
        });
    }
    Err(report.failure().with_field(ports.0, ports.1))
}

/// Whether Cargo gets the Auris that the project names, and whether this command fits it.
fn check_auris(report: &mut Report, folder: &Path) {
    // Cargo can wait long for a server that does not answer.
    output::print_error("Asking Cargo for the project's Auris. This can use the network");
    let metadata = report.add(SOURCE, read_project(folder), |_| String::new());
    let Some(metadata) = metadata else {
        report.skip(RELEASE, SOURCE);
        return;
    };
    report.add(RELEASE, Packages::new(&metadata).system(), |system| {
        if system.local {
            format!("local copy in {}", system.folder.display())
        } else {
            system.source.clone()
        }
    });
}

fn read_project(folder: &Path) -> Result<Value, Failure> {
    let copy = new_folder(&env::temp_dir(), "doctor")?;
    let metadata = toolchain::quiet_metadata(folder, &copy);
    let _ = fs::remove_dir_all(&copy);
    metadata?.map_err(|said| {
        let reason = cargo_reason(&said);
        let system = format!("`{}`", crate::packages::SYSTEM);
        let about = |words: &str| said.contains(&format!("{words} {system}"));
        Failure::failed(if about("dependency") || about("get") {
            format!(
                "Cargo cannot get Auris: {reason}. Check the auris line in Cargo.toml, your network, and that you may read the repository"
            )
        } else {
            format!("Cargo cannot read the project: {reason}. Correct this and try again")
        })
    })
}

/// A new folder that only this user can read. Everyone can write to the folder for temporary files
/// on some systems, so one that is there already can hold a trap, such as a link.
pub fn new_folder(parent: &Path, name: &str) -> Result<PathBuf, Failure> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let mut number = 0;
    loop {
        let folder = parent.join(format!("auris-{name}-{}-{number}", process::id()));
        match builder.create(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && number < 100 => number += 1,
            Err(e) => {
                let folder = folder.display();
                return Err(Failure::failed(format!("cannot create {folder}: {e}")));
            }
        }
    }
}

/// The lines that matter in an error of Cargo: the first line of the error and of every
/// cause, without those that only say which step it was.
fn cargo_reason(said: &str) -> String {
    const STEPS: [&str; 3] = [
        "failed to get `",
        "failed to load source for ",
        "failed to clone into",
    ];
    let mut parts = Vec::new();
    let mut lines = said.lines().map(str::trim);
    while let Some(line) = lines.next() {
        let part = match line.strip_prefix("error: ") {
            Some(error) => error,
            None if line == "Caused by:" => lines.next().unwrap_or_default(),
            // The place in Cargo.toml.
            None => match line.strip_prefix("--> ") {
                Some(place) => place,
                None => continue,
            },
        };
        if !STEPS.iter().any(|step| part.starts_with(step)) {
            parts.push(part);
        }
    }
    if parts.is_empty() {
        return said.trim().to_owned();
    }
    parts.join(": ")
}

fn check_board(report: &mut Report, port: &str, target: &Target) {
    let answer = port::choose(Some(port)).and_then(|port| {
        port::check_free(&port)?;
        output::print_error(&format!(
            "Reading the board on {}. This restarts it",
            port.display()
        ));
        let output = board::run(&port, "hard-reset", &[OsStr::new("board-info")], "Reading the board", |problem| {
            format!(
                "the board on {} does not answer: {problem}. Check the cable, hold the board's BOOT button if it has one, and try again",
                port.display()
            )
        })?;
        // It says there if it only guesses the flash size.
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text += &String::from_utf8_lossy(&output.stderr);
        Ok((port, text))
    });
    let Some((_, info)) = report.add(BOARD, answer, |(port, _)| {
        format!("ESP32 on {}", port.display())
    }) else {
        return;
    };
    let minimum = &target.minimum_revision;
    let needed = &target.flash_size;
    let target = &target.id;
    let revision = check_revision(&info, minimum, target);
    report.add("chip revision", revision, |found| {
        format!("{found}, and {target} needs {minimum} or newer")
    });
    let size = check_flash_size(&info, needed, target);
    report.add("flash size", size, |found| {
        format!("{found}, and {target} needs {needed}")
    });
}

/// Finds `Chip type:         esp32 (revision v3.1)`.
fn check_revision<'a>(info: &'a str, minimum: &str, target: &str) -> Result<&'a str, Failure> {
    let number = |text: &str| {
        let (major, minor) = text.split_once('.')?;
        Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
    };
    let found = info.split_once("(revision v").and_then(|(_, rest)| {
        let found = rest.split_once(')')?.0;
        Some((found, number(found)?))
    });
    match found {
        None => Err(Failure::failed(
            "espflash did not say which revision the chip has. Try again",
        )),
        Some((found, numbers)) if Some(numbers) >= number(minimum) => Ok(found),
        Some((found, _)) => Err(Failure::failed(format!(
            "the chip has revision {found}, but {target} needs {minimum} or newer. A chip cannot be updated, so use a newer board"
        ))),
    }
}

/// Finds `Flash size:        4MB`.
fn check_flash_size<'a>(info: &'a str, needed: &str, target: &str) -> Result<&'a str, Failure> {
    let line = info.lines().find_map(|l| l.strip_prefix("Flash size:"));
    let found = line
        .map(str::trim)
        .and_then(|size| Some((size, flash_kib(size)?)));
    match found {
        Some(_) if info.contains("Could not detect flash size") => Err(Failure::failed(
            "espflash cannot tell the size of the flash. Try again. If that does not help, the flash chip may be damaged or unknown",
        )),
        None => Err(Failure::failed(
            "espflash did not say how big the flash is. Try again",
        )),
        Some((found, size)) if Some(size) >= flash_kib(needed) => Ok(found),
        Some((found, _)) => Err(Failure::failed(format!(
            "the board has {found} of flash, but {target} needs {needed}. Use a board with a real {target}, or another target"
        ))),
    }
}

/// Hides names, passwords and tokens in the addresses that Cargo repeats from Cargo.toml.
/// Such an address can be wrong, so this hides too much rather than too little.
fn without_secrets(text: &str) -> String {
    // Cargo puts what it could not read between backquotes, also with spaces inside.
    let parts = text.split('`').enumerate().map(|(i, part)| {
        if i % 2 == 1 {
            return hide_secrets(part);
        }
        let words: Vec<_> = part.split(char::is_whitespace).map(hide_secrets).collect();
        words.join(" ")
    });
    parts.collect::<Vec<_>>().join("`")
}

fn hide_secrets(address: &str) -> String {
    // A path, which is no address.
    if address.starts_with('/') || Path::new(address).is_absolute() {
        return address.to_owned();
    }
    let scheme = address
        .find("://")
        .filter(|end| !address[..*end].contains('@'));
    let (scheme, mut rest) = address.split_at(scheme.map_or(0, |end| end + 3));
    let mut out = scheme.to_owned();
    if let Some((user, host)) = rest.rsplit_once('@') {
        // The name in ssh://git@host is no secret.
        if scheme.ends_with("ssh://") && !user.contains([':', '/', '?']) {
            out += user;
        } else {
            out += "***";
        }
        // This `@` can also be part of a token.
        if user.contains('?') {
            return out;
        }
        out += "@";
        rest = host;
    }
    for (i, field) in rest.split_inclusive(['?', '&']).enumerate() {
        let value = field.trim_end_matches(['?', '&', ':']);
        let public = ["tag=", "branch=", "rev="];
        if i == 0 || value.is_empty() || public.iter().any(|name| value.starts_with(name)) {
            out += field;
            continue;
        }
        if let Some((name, _)) = value.split_once('=') {
            out += name;
            out += "=";
        }
        out += "***";
        out += &field[value.len()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From espflash 4.7.0.
    const INFO: &str = "Chip type:         esp32 (revision v3.1)\nCrystal frequency: 40 MHz\nFlash size:        4MB\nFeatures:          WiFi, BT\n";

    #[cfg(unix)]
    #[test]
    fn a_folder_that_somebody_else_made_is_not_used() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let parent = env::temp_dir().join(format!("auris-test-doctor-{}", process::id()));
        fs::create_dir(&parent).unwrap();
        fs::write(parent.join("mine"), "as before").unwrap();
        let trap = parent.join(format!("auris-doctor-{}-0", process::id()));
        fs::create_dir(&trap).unwrap();
        symlink(parent.join("mine"), trap.join("Cargo.lock")).unwrap();
        let folder = new_folder(&parent, "doctor").unwrap();
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        let is_empty = fs::read_dir(&folder).unwrap().next().is_none();
        fs::remove_dir_all(&parent).unwrap();
        assert!(folder != trap && is_empty);
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn revision_and_flash_size_have_a_minimum() {
        for (from, to, revision, size) in [
            ("", "", true, true),
            ("v3.1", "v3.0", true, true),
            ("v3.1", "v2.9", false, true),
            ("v3.1", "v10.0", true, true),
            ("v3.1", "3", false, true),
            ("4MB", "16MB", true, true),
            ("4MB", "2MB", true, false),
            ("4MB", "512KB", true, false),
            ("4MB", "unknown", true, false),
            ("4MB\n", "4MB\nCould not detect flash size (", true, false),
        ] {
            let info = INFO.replacen(from, to, 1);
            assert_eq!(check_revision(&info, "3.0", "x").is_ok(), revision, "{to}");
            assert_eq!(check_flash_size(&info, "4MB", "x").is_ok(), size, "{to}");
        }
    }

    #[test]
    fn the_reason_of_cargo_is_short() {
        let said = "    Updating git repository `https://h/a`\nerror: failed to get `auris-os` as a dependency of package `device v0.1.0 (/p)`\n\nCaused by:\n  failed to load source for dependency `auris`\n\nCaused by:\n  unable to update https://h/a?tag=v0.1.0\n\nCaused by:\n  failed to clone into: /c\n\nCaused by:\n  failed to authenticate when downloading repository\n\n  * attempted to find username/password\n";
        assert_eq!(
            cargo_reason(said),
            "unable to update https://h/a?tag=v0.1.0: failed to authenticate when downloading repository"
        );
        let said = "error: unclosed table, expected `]`\n --> Cargo.toml:1:6\n  |\n1 | [pack\n";
        assert_eq!(
            cargo_reason(said),
            "unclosed table, expected `]`: Cargo.toml:1:6"
        );
        assert_eq!(cargo_reason("killed\n"), "killed");
    }

    #[test]
    fn secrets_in_addresses_are_not_shown() {
        for (text, shown) in [
            (
                "get https://me:pass@h/a?tag=v1: no",
                "get https://***@h/a?tag=v1: no",
            ),
            (
                "`https://token@h/a` https://h/b",
                "`https://***@h/a` https://h/b",
            ),
            ("https://me:p@ss@h", "https://***@h"),
            ("https://me:p'ss@h/a: no", "https://***@h/a: no"),
            ("`https://me:p/s?s@h/a`: no", "`https://***`: no"),
            ("`https://me:p/s s@h/a`: no", "`https://***@h/a`: no"),
            ("`me:pass@h/a` token@h/a", "`***@h/a` ***@h/a"),
            ("me:pass@https://h/a", "***@https://h/a"),
            (
                "https://h/a?private_token=pass&tag=v1&pass#12: no",
                "https://h/a?private_token=***&tag=v1&***: no",
            ),
            ("https://h/a?key=pa@ss no", "https://*** no"),
            (
                "ssh://git@h/a ssh://git:pass@h/a",
                "ssh://git@h/a ssh://***@h/a",
            ),
            ("no address `/a@b/c?d`: why?", "no address `/a@b/c?d`: why?"),
        ] {
            assert_eq!(without_secrets(text), shown);
        }
    }
}
