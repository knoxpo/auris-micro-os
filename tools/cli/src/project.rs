//! Finds a project, and reads the files that Cargo does not know: `auris.toml` and the board
//! file. `auris-board` reads and checks them.

use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

use auris_board::{Dependency, LOCK, Problem, QUESTION, Refused, SETTINGS, Sources, Target};

use crate::{
    device_crate,
    output::{Failure, array, object, print_error, string},
    toolchain,
};

pub struct Project {
    pub folder: PathBuf,
    pub files: auris_board::Project,
}

impl Project {
    pub fn target(&self) -> &str {
        &self.files.target.id
    }

    pub fn show_warnings(&self) {
        show_warnings(&self.files.warnings);
    }
}

pub fn show_warnings(warnings: &[Problem]) {
    if !warnings.is_empty() {
        print_error(&warning_lines(warnings));
    }
}

pub fn here() -> Result<PathBuf, Failure> {
    env::current_dir().map_err(|e| Failure::failed(format!("cannot open the current folder: {e}")))
}

/// Finds the project from any folder inside it, as Cargo does.
pub fn folder(from: &Path) -> Option<&Path> {
    from.ancestors().find(|f| f.join(SETTINGS).is_file())
}

/// The project's name in Cargo.toml, or else the name of its folder.
pub fn name(folder: &Path) -> String {
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
    let manifest = manifest.parse::<toml_edit::Document<String>>().ok();
    let name = manifest
        .as_ref()
        .and_then(|m| m.get("package")?.get("name")?.as_str());
    let folder = folder.file_name().unwrap_or_default().to_string_lossy();
    name.unwrap_or(&folder).to_owned()
}

/// As [`folder`], or says that there is none.
pub fn need_folder(from: &Path) -> Result<&Path, Failure> {
    folder(from).ok_or_else(|| {
        Failure::usage(format!(
            "there is no {SETTINGS} in {} or above it. Go to the folder of a project that `auris new` made",
            from.display()
        ))
    })
}

/// Which packages the project names. Asked only if the board file has a driver that is not in Auris.
#[derive(Clone, Copy)]
pub enum Packages {
    /// Those of the last build. Uses no network and changes nothing.
    Known,
    /// Before a build. Cargo may download packages, and may write Cargo.lock if it is not locked.
    ForBuild { locked: bool },
}

impl Packages {
    pub fn ask(self, folder: &Path, target: &Target) -> Result<Vec<Dependency>, String> {
        let mut cargo = toolchain::cargo_to_look().map_err(|f| f.message().to_owned())?;
        cargo.current_dir(folder).stdin(Stdio::null());
        cargo.args(QUESTION);
        cargo.args(["--filter-platform", target.triple()]);
        match self {
            Self::Known => {
                cargo.args(["--offline", "--locked"]);
            }
            Self::ForBuild { locked } => {
                cargo.args(locked.then_some("--locked"));
            }
        }
        let output = cargo
            .output()
            .map_err(|e| format!("cannot start Cargo: {e}"))?;
        auris_board::answer(&output)
    }
}

pub fn find(from: &Path) -> Result<Project, Failure> {
    find_with(from, Packages::Known)
}

/// As [`find`], before a build of the project.
///
/// Gives each new volume in flash its place, and writes that into `storage.lock`. A release has to have all of them
/// there already: if nobody commits that file, the next release could have other places, and lose the files on devices.
pub fn find_to_build(from: &Path, locked: bool, is_release: bool) -> Result<Project, Failure> {
    let mut project = find_with(from, Packages::ForBuild { locked })?;
    if let Some(text) = &project.files.storage.new_lock {
        if locked || is_release {
            let why = if locked {
                "with --locked nothing may change"
            } else {
                "a release does not choose places"
            };
            return Err(Failure::failed(format!(
                "{SETTINGS} has a volume that {LOCK} does not have yet, and {why}. Run `auris build` once, and commit {LOCK}"
            )));
        }
        write_lock(&project.folder, project.files.storage.has_lock, text)?;
        print_error(&format!(
            "{LOCK} now says where each volume is in flash. Keep it in Git, because devices have their files there"
        ));
        project.files.storage.new_lock = None;
    }
    Ok(project)
}

/// Whole or not at all, because half of the file would give volumes other places.
fn write_lock(folder: &Path, was_read: bool, text: &str) -> Result<(), Failure> {
    let (path, new) = (folder.join(LOCK), folder.join(format!("{LOCK}.new")));
    let write = || {
        // One that is there and could not be read has places that would be lost.
        if !was_read && path.symlink_metadata().is_ok() {
            return Err(io::Error::other("it is there, but cannot be read"));
        }
        let mut file = File::create(&new)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&new, &path)
    };
    write().map_err(|e| Failure::failed(format!("cannot write {}: {e}", path.display())))
}

fn find_with(from: &Path, packages: Packages) -> Result<Project, Failure> {
    let folder = need_folder(from)?;
    if matches!(packages, Packages::ForBuild { .. }) {
        // Before Cargo is asked for anything, which a wrong entry can already stop.
        device_crate::check_entry(folder)?;
    }
    let open = |file: &str| fs::read_to_string(folder.join(file)).map_err(|e| e.to_string());
    let ask = |target: &Target| packages.ask(folder, target);
    project(folder, auris_board::read_from(&Sources::new(&open, &ask)))
}

/// As [`find`], for a project that may still lack the drivers in its board file.
pub fn find_to_add(from: &Path) -> Result<Project, Failure> {
    let folder = need_folder(from)?;
    project(folder, auris_board::read_without_packages(folder))
}

fn project(
    folder: &Path,
    files: Result<auris_board::Project, Refused>,
) -> Result<Project, Failure> {
    Ok(Project {
        folder: folder.to_owned(),
        files: files.map_err(refused)?,
    })
}

/// The problems as the message, and everything as JSON.
pub fn refused(refused: Refused) -> Failure {
    let failure = Failure::failed(auris_board::lines(&refused.problems))
        .with_field("problems", problems_json(&refused.problems))
        .with_field("warnings", problems_json(&refused.warnings));
    if refused.warnings.is_empty() {
        failure
    } else {
        failure.with_list(warning_lines(&refused.warnings))
    }
}

fn warning_lines(warnings: &[Problem]) -> String {
    let lines: Vec<_> = warnings.iter().map(|w| format!("warning: {w}")).collect();
    lines.join("\n")
}

pub fn problems_json(problems: &[Problem]) -> String {
    array(problems.iter().map(|p| {
        object(&[
            ("file", string(&p.file)),
            ("line", p.line.map_or("null".into(), |n| n.to_string())),
            ("code", p.code.map_or("null".into(), string)),
            ("text", string(&p.text)),
        ])
    }))
}
