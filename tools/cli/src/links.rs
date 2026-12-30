//! The folders of Auris with a compiler in them, and their names in rustup. rustup replaces a name
//! without asking, so everything here looks first whose it is.

use std::{fs, path::Path};

use sha2::{Digest, Sha256};

use crate::{
    choice::{PREFIX, real},
    output::{Failure, string},
    toolchain::{self, LINKER, OLD_NAME, exe, in_rustup, rustup},
};

/// Is in every folder that Auris made, and nowhere else.
pub const MARK: &str = "auris-tool.toml";
/// Of a link to a folder that somebody chose by its path.
const PATH_PREFIX: &str = "auris-path-";
/// In AURIS_HOME. One name in each line.
const NAMES: &str = "rustup-names";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Leads to this folder.
    Right,
    Missing,
    /// Auris made it, and it leads elsewhere or nowhere.
    Old,
    Foreign,
}

/// Whether Auris made this folder, so that it may change or delete it.
pub fn is_ours(folder: &Path) -> bool {
    let Ok(parent) = toolchain::compilers_folder() else {
        return false;
    };
    folder.join(MARK).is_file()
        && folder
            .parent()
            .is_some_and(|found| real(found) == real(&parent))
}

/// Whether a folder of espflash or espup is one of Auris. An older `auris` left no mark, and put only
/// the program there.
pub fn is_our_tool(folder: &Path, name: &str) -> bool {
    if folder.join(MARK).is_file() {
        return true;
    }
    let program = exe(name);
    fs::read_dir(folder).is_ok_and(|mut entries| {
        entries.all(|entry| entry.is_ok_and(|entry| *entry.file_name() == *program))
    })
}

/// Deletes a folder of Auris. It gets another name first, in one step, so that one that was interrupted
/// leaves nothing in the place of the tool. The next `setup` and the uninstaller know such names.
pub fn delete(folder: &Path) -> Result<(), Failure> {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let going = folder.with_file_name(format!(".download-{}-{name}", std::process::id()));
    fs::rename(folder, &going)
        .and_then(|()| fs::remove_dir_all(&going))
        .map_err(|e| Failure::failed(format!("cannot delete {}: {e}", folder.display())))
}

/// What this name in rustup is, compared with the folder that it should lead to.
pub fn state(name: &str, folder: &Path) -> Result<State, Failure> {
    let place = in_rustup(name)?;
    let Ok(about) = fs::symlink_metadata(&place) else {
        return Ok(State::Missing);
    };
    if folder.exists() && real(&place) == real(folder) {
        return Ok(State::Right);
    }
    let own = [toolchain::compilers_folder()?, in_rustup(OLD_NAME)?];
    let ours = |to: &Path| {
        name.starts_with(PATH_PREFIX)
            || own
                .iter()
                .any(|own| to.starts_with(own) || real(to).starts_with(real(own)))
    };
    Ok(match about.is_symlink().then(|| fs::read_link(&place)) {
        Some(Ok(to)) if ours(&to) => State::Old,
        _ => State::Foreign,
    })
}

pub fn refuse(name: &str) -> Result<Failure, Failure> {
    Ok(Failure::failed(format!(
        "rustup has a toolchain {name} already, in {}, and Auris did not make it. It stays as it is. Give it another name, or remove it with `rustup toolchain uninstall {name}`",
        in_rustup(name)?.display()
    )))
}

/// Gives this folder the name, if it is free or belongs to Auris.
pub fn make(name: &str, folder: &Path) -> Result<(), Failure> {
    match state(name, folder)? {
        State::Right => return Ok(()),
        State::Foreign => return Err(refuse(name)?),
        State::Missing | State::Old => {}
    }
    ask(&["toolchain", "link", name, &folder.to_string_lossy()])?;
    note(name)
}

/// Another AURIS_HOME of the same person can have names that lead to the same place. So uninstalling
/// takes away only the names that are listed here, and those that lead into this AURIS_HOME.
fn note(name: &str) -> Result<(), Failure> {
    let file = toolchain::auris_home()?.join(NAMES);
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    if text.lines().any(|line| line == name) {
        return Ok(());
    }
    text += name;
    text.push('\n');
    fs::create_dir_all(file.parent().expect("it is in a folder"))
        .and_then(|()| fs::write(&file, text))
        .map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))
}

/// Takes the name away, if it belongs to Auris. The folder stays.
pub fn remove(name: &str, folder: &Path) -> Result<bool, Failure> {
    if !matches!(state(name, folder)?, State::Right | State::Old) || !in_rustup(name)?.is_symlink()
    {
        return Ok(false);
    }
    ask(&["toolchain", "uninstall", name]).map(|()| true)
}

fn ask(args: &[&str]) -> Result<(), Failure> {
    let output = rustup().args(args).output();
    let output = output.map_err(|e| toolchain::no_start("rustup", &e))?;
    if output.status.success() {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "`rustup {}` failed: {}",
        args[..2].join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

/// The name in rustup for a folder that somebody chose by its path.
pub fn name_of_path(folder: &Path) -> String {
    let digest = Sha256::digest(real(folder).to_string_lossy().as_bytes());
    let digest: String = digest[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{PATH_PREFIX}{digest}")
}

/// Whether Auris gives such names.
pub fn is_our_name(name: &str) -> bool {
    name.starts_with(PREFIX) || name.starts_with(PATH_PREFIX)
}

/// The override that rustup itself has for exactly this folder.
pub fn override_of(project: &Path) -> Result<Option<String>, Failure> {
    let output = rustup().args(["override", "list"]).output();
    let output = output.map_err(|e| toolchain::no_start("rustup", &e))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let project = real(project);
    // The path, a tab and the name, both with spaces after them up to a width.
    let found = text.lines().filter_map(|line| line.rsplit_once('\t'));
    let mut found = found.filter(|(path, _)| real(Path::new(listed(path))) == project);
    Ok(found.next().map(|(_, name)| name.trim().to_owned()))
}

/// The folder of one line, without what rustup adds after it.
fn listed(path: &str) -> &str {
    let path = path.trim_end();
    let gone = [" (not exist)", " (not a directory)"];
    let found = gone.iter().find_map(|end| path.strip_suffix(end));
    found.map_or(path, str::trim_end)
}

pub fn set_override(project: &Path, name: &str) -> Result<(), Failure> {
    ask(&[
        "override",
        "set",
        name,
        "--path",
        &real(project).to_string_lossy(),
    ])
}

pub fn unset_override(project: &Path) -> Result<(), Failure> {
    ask(&[
        "override",
        "unset",
        "--path",
        &real(project).to_string_lossy(),
    ])
}

/// Cargo without `auris` finds the linker only in PATH, but rustc also looks into this folder of its
/// own toolchain. The program there starts the GCC of the same version, from its own place, so that
/// the whole folder can be moved. A link does not work, because GCC looks for its parts beside it.
pub fn write_linker(folder: &Path, computer: &str, gcc: &str) -> Result<(), Failure> {
    // Windows starts no such text. `PATH` decides there.
    if cfg!(windows) {
        return Ok(());
    }
    let bin = folder.join("lib/rustlib").join(computer).join("bin");
    let file = bin.join(exe(LINKER));
    let text = format!(
        "#!/bin/sh\n# From `auris setup`, for Cargo without `auris`.\nexec \"${{0%/*}}/../../../../xtensa-esp-elf/esp-{gcc}/xtensa-esp-elf/bin/{LINKER}\" \"$@\"\n"
    );
    let write = || {
        fs::create_dir_all(&bin)?;
        fs::write(&file, text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    };
    write().map_err(|e: std::io::Error| {
        Failure::failed(format!("cannot write {}: {e}", file.display()))
    })
}

/// Says that this folder is one of Auris, and what is in it.
pub fn mark(
    folder: &Path,
    name: &str,
    number: &str,
    gcc: Option<&str>,
    address: &str,
) -> Result<(), Failure> {
    let file = folder.join(MARK);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let text = format!(
        "# `auris` made this folder, and `auris tools remove` deletes it.\nschema = 1\nname = {}\nversion = {}\n{}address = {}\n# Seconds since 1970.\ninstalled = {}\n",
        string(name),
        string(number),
        gcc.map_or(String::new(), |gcc| format!("gcc = {}\n", string(gcc))),
        string(address),
        now.map_or(0, |now| now.as_secs())
    );
    fs::write(&file, text)
        .map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))
}
