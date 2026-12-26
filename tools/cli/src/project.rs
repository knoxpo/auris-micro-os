//! Finds a project, and reads the files that Cargo does not know: `auris.toml` and the board
//! file. `auris-board` reads and checks them.

use std::{
    env,
    path::{Path, PathBuf},
};

use auris_board::{Problem, SETTINGS};

use crate::output::{Failure, array, object, print_error, string};

pub struct Project {
    pub folder: PathBuf,
    pub files: auris_board::Project,
}

impl Project {
    pub fn target(&self) -> &str {
        &self.files.target.id
    }

    pub fn show_warnings(&self) {
        for warning in &self.files.warnings {
            print_error(&format!("warning: {warning}"));
        }
    }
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
    let files = auris_board::read(folder).map_err(|problems| {
        Failure::failed(auris_board::lines(&problems))
            .with_fields(vec![("problems", problems_json(&problems))])
    })?;
    Ok(Project {
        folder: folder.to_owned(),
        files,
    })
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
