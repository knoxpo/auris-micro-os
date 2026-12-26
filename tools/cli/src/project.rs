//! Reads the files of a project that Cargo does not know: `auris.toml` and the board file.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use toml_edit::{DocumentMut, Item, TableLike};

use crate::{
    new::{self, TARGETS},
    output::Failure,
};

const SETTINGS: &str = "auris.toml";

#[derive(Debug)]
pub struct Project {
    pub folder: PathBuf,
    pub profile: String,
    pub target: &'static str,
    /// As the target file has it, such as 4MB.
    pub flash_size: &'static str,
}

pub fn here() -> Result<PathBuf, Failure> {
    env::current_dir().map_err(|e| Failure::failed(format!("cannot open the current folder: {e}")))
}

/// Finds the project from any folder inside it, as Cargo does.
pub fn folder(from: &Path) -> Option<&Path> {
    from.ancestors().find(|f| f.join(SETTINGS).is_file())
}

pub fn find(from: &Path) -> Result<Project, Failure> {
    let Some(folder) = folder(from) else {
        return Err(Failure::usage(format!(
            "there is no {SETTINGS} in {} or above it. Go to the folder of a project that `auris new` made",
            from.display()
        )));
    };
    let settings = read(folder, SETTINGS)?;
    only(&*settings, SETTINGS, "", &["schema", "app"])?;
    match settings.get("schema").and_then(Item::as_integer) {
        Some(1) => {}
        Some(other) => {
            return Err(Failure::failed(format!(
                "{SETTINGS} has schema = {other}, but this command knows only 1. Use the `auris` command of the release that the project uses"
            )));
        }
        None => {
            return Err(Failure::failed(format!(
                "schema is missing in {SETTINGS}. Add `schema = 1` as the first line"
            )));
        }
    }
    let app = table(&*settings, SETTINGS, "app")?;
    only(app, SETTINGS, " in [app]", &["profile", "board"])?;
    let profile = text(app, SETTINGS, "app", "profile")?;
    new::check_profile(profile).map_err(|e| e.in_file(SETTINGS))?;
    let board_file = text(app, SETTINGS, "app", "board")?;

    // The rest of the board file is not used yet.
    let board = read(folder, board_file)?;
    let id = text(
        table(&*board, board_file, "board")?,
        board_file,
        "board",
        "target",
    )?;
    let Some(&(target, file)) = TARGETS.iter().find(|(known, _)| *known == id) else {
        return Err(Failure::failed(format!(
            "{board_file}: there is no target {id}. The targets are: {}",
            new::ids(TARGETS)
        )));
    };
    Ok(Project {
        folder: folder.to_owned(),
        profile: profile.to_owned(),
        target,
        flash_size: new::value(file, "flash_size"),
    })
}

fn read(folder: &Path, file: &str) -> Result<DocumentMut, Failure> {
    fs::read_to_string(folder.join(file))
        .map_err(|e| Failure::failed(format!("cannot read {file}: {e}")))?
        .parse()
        .map_err(|e| Failure::failed(format!("{file} is not valid: {e}")))
}

/// Refuses settings that nothing would read, such as a misspelled one.
fn only(table: &dyn TableLike, file: &str, place: &str, known: &[&str]) -> Result<(), Failure> {
    match table.iter().find(|(key, _)| !known.contains(key)) {
        None => Ok(()),
        Some((key, _)) => Err(Failure::failed(format!(
            "{file} has an unknown setting {key}{place}. The settings there are: {}",
            known.join(", ")
        ))),
    }
}

fn table<'a>(
    parent: &'a dyn TableLike,
    file: &str,
    name: &str,
) -> Result<&'a dyn TableLike, Failure> {
    parent
        .get(name)
        .and_then(Item::as_table_like)
        .ok_or_else(|| Failure::failed(format!("[{name}] is missing in {file}")))
}

fn text<'a>(
    table: &'a dyn TableLike,
    file: &str,
    name: &str,
    key: &str,
) -> Result<&'a str, Failure> {
    table.get(key).and_then(Item::as_str).ok_or_else(|| {
        Failure::failed(format!(
            "{key} is missing in [{name}] of {file}, or is not text in quotes"
        ))
    })
}
