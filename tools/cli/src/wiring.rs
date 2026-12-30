//! `auris board check` and `auris board init`: board files. `auris-board` has the checks.

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use auris_board::{Board, Sources, TARGETS, Target};

use crate::{
    commands::Options,
    new,
    output::{Failure, array, object, string},
    project::{self, Packages, problems_json},
    prompt, ui,
};

/// Added to a new board file. A test reads them without the `#`.
const EXAMPLES: &str = r#"
# Examples. Remove the `# ` in front, and change them to what is really there.
# `auris inspect pins` shows which pins are free, and `auris board check` checks this file.
#
# [devices.light]
# driver = "auris-gpio-led"
# bind = { output = 23 }
#
# [devices.button]
# driver = "auris-gpio-button"
# bind = { input = 32 }
# active_low = true
# pull = "up"
#
# [buses.i2c0]
# type = "i2c"
# bind = { sda = 21, scl = 22 }
# frequency_hz = 100000
# pull_up_ohms = 4700
#
# [devices.sensor]
# driver = "auris-i2c-device"
# bind = { bus = "i2c0" }
# address = 0x68
"#;

pub fn check(options: &Options, json: bool) -> Result<String, Failure> {
    let here = project::here()?;
    let (file, board, target, warnings) = match &options.word {
        None => {
            let files = project::find(&here)?.files;
            (files.board_file, files.board, files.target, files.warnings)
        }
        Some(file) => {
            // The file is named from here, but what it names is found from the project's folder.
            let folder = project::folder(&here).unwrap_or(&here);
            let open = |name: &str| {
                let from = if name == file { here.as_path() } else { folder };
                fs::read_to_string(from.join(name)).map_err(|e| e.to_string())
            };
            let ask = |target: &Target| Packages::Known.ask(folder, target);
            let wiring = auris_board::read_board(file, &Sources::new(&open, &ask));
            let wiring = wiring.map_err(project::refused)?;
            (file.clone(), wiring.board, wiring.target, wiring.warnings)
        }
    };
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("board", string(&file)),
            ("target", string(&target.id)),
            ("buses", array(board.buses.iter().map(|b| string(&b.name)))),
            (
                "devices",
                array(board.devices.iter().map(|d| string(&d.name))),
            ),
            ("warnings", problems_json(&warnings)),
        ]));
    }
    project::show_warnings(&warnings);
    Ok(ui::result(&summary(&file, &board, &target, warnings.len())))
}

fn summary(file: &str, board: &Board, target: &Target, warnings: usize) -> String {
    let names = |names: Vec<&str>| match names[..] {
        [] => "none".to_owned(),
        _ => names.join(", "),
    };
    format!(
        "Checked {file}, no problems\n  target    {}\n  buses     {}\n  devices   {}\n  warnings  {warnings}",
        target.id,
        names(board.buses.iter().map(|b| b.name.as_str()).collect()),
        names(board.devices.iter().map(|d| d.name.as_str()).collect()),
    )
}

pub fn init(options: &Options, json: bool) -> Result<String, Failure> {
    let ask = prompt::allowed();
    let here = project::here()?;
    let project = project::need_folder(&here)?.to_owned();
    // As in `auris new`, everything that is there is checked before the first question.
    if options.word.is_none() && !ask {
        let message = "the name is missing, such as in `auris board init device-2`";
        return Err(Failure::usage(message));
    }
    if let Some(name) = &options.word {
        check_name(name, &project)?;
    }
    let given = |name: &str| options.value(name).map(str::to_owned);
    let (target, board) = (given("--target"), given("--board"));
    let no_module = target.is_none() && board.is_none();
    if !(ask && no_module) {
        new::choose_target(TARGETS, target.as_deref(), board.as_deref())?;
    }

    let name = match &options.word {
        Some(name) => name.clone(),
        None => {
            let project = project.clone();
            let check = move |name: &str| check_name(name, &project);
            prompt::text("What is the board called?", "device-2", check)?
        }
    };
    let (target, board) = if no_module {
        new::ask_module()?
    } else {
        (target, board)
    };
    let (target, _) = new::choose_target(TARGETS, target.as_deref(), board.as_deref())?;
    let (module, text) = match &board {
        Some(id) => (["--board", id], new::known_board(id)),
        None => (
            ["--target", target],
            new::empty_board(&name, target) + EXAMPLES,
        ),
    };

    let file = file_of(&name);
    write(&project, &file, &text)?;
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("board", string(&file)),
            ("target", string(target)),
        ]));
    }
    let next = format!(
        "Next: write into it what is connected, and check it with auris board check {file}\nTo use it, set board = \"{file}\" in auris.toml"
    );
    let text = ui::result(&format!("Created {file}\n  target  {target}"));
    let asked = ask && (options.word.is_none() || no_module);
    Ok(if asked {
        let again = ui::command(&["board", "init", &name, module[0], module[1]]);
        format!("{text}\nThe same without questions:\n  {again}\n{next}")
    } else {
        format!("{text}\n{next}")
    })
}

/// From the folder of the project, as auris.toml names it.
fn file_of(name: &str) -> String {
    format!("boards/{name}.toml")
}

fn check_name(name: &str, project: &Path) -> Result<(), Failure> {
    new::check_file_name(name, "board")?;
    let file = file_of(name);
    match project.join(&file).symlink_metadata() {
        Ok(_) => Err(new::exists(&file)),
        Err(_) => Ok(()),
    }
}

/// Never replaces a file.
fn write(project: &Path, file: &str, text: &str) -> Result<(), Failure> {
    let failed = |e: io::Error| Failure::failed(format!("cannot create {file}: {e}"));
    let path = project.join(file);
    fs::create_dir_all(project.join("boards")).map_err(failed)?;
    let mut new = fs::File::create_new(&path).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => new::exists(file),
        _ => failed(e),
    })?;
    new.write_all(text.as_bytes()).map_err(|e| {
        let _ = fs::remove_file(&path);
        failed(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_appears_after_the_checks_is_not_replaced() {
        let folder = std::env::temp_dir().join(format!("auris-wiring-{}", std::process::id()));
        write(&folder, "boards/a.toml", "first").unwrap();
        let error = write(&folder, "boards/a.toml", "second").unwrap_err();
        let text = fs::read_to_string(folder.join("boards/a.toml")).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(error.message().contains("exists already"), "{error:?}");
        assert_eq!(text, "first");
    }

    #[test]
    fn the_examples_in_a_new_file_are_right() {
        let read = |text: String| {
            let open = |_: &str| Ok(text.clone());
            let sources = Sources::new(&open, &|_| panic!("no example needs a package"));
            let wiring = auris_board::read_board("x.toml", &sources).unwrap();
            assert_eq!(wiring.warnings, []);
            (wiring.board.buses.len(), wiring.board.devices.len())
        };
        for (target, _) in TARGETS {
            let text = new::empty_board("x", target) + EXAMPLES;
            assert_eq!(read(text.clone()), (0, 0));
            let (_, examples) = EXAMPLES.split_once("#\n").unwrap();
            let used = examples.replace("# ", "").replace("#\n", "\n");
            assert_eq!(read(new::empty_board("x", target) + &used), (1, 3));
        }
    }
}
