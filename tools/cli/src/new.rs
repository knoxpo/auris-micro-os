//! `auris new`: checks everything first, then writes the project.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use auris_board::{FlashSize, PROFILES, Profile, TARGETS, flash_kib};

use crate::{
    IS_RELEASE,
    choice::{PREFIX, Tool, Wanted},
    commands::{Options, did_you_mean},
    device_crate,
    output::{Failure, array, object, print_error, string},
    prompt, ui,
};

/// The repository that this command was built from. A release works without it, and must not hold
/// a path of the computer that built it.
pub const BUILT_FROM: Option<&str> = if IS_RELEASE {
    None
} else {
    Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
};

const REPOSITORY: &str = "https://github.com/knoxpo/auris-micro-os";

/// Only boards for users. Those of the tests of Auris are beside their programs in examples/.
const BOARDS: &[(&str, &str)] = &[(
    "esp32-devkit-v1",
    include_str!("../../../boards/esp32-devkit-v1/board.toml"),
)];

const MANIFEST: &str = include_str!("../template/Cargo.toml.in");
pub const LOCKFILE: &str = include_str!("../../../Cargo.lock");
const MAIN: &str = include_str!("../../../examples/esp32/hello/src/main.rs");
const BUILD: &str = include_str!("../../../examples/esp32/hello/build.rs");
const CARGO_CONFIG: &str = r#"[build]
target = "xtensa-esp32-none-elf"

[unstable]
build-std = ["core", "alloc"]
trim-paths = true
"#;

/// The file that pins the compiler of a project. rustup reads it too.
pub fn toolchain(wanted: &Wanted) -> String {
    format!(
        "# Espressif's Rust compiler, and the GCC that belongs to it. If it is missing: auris setup\n[toolchain]\nchannel = \"{PREFIX}{}\"\n",
        wanted.text()
    )
}

/// Path in the project, and contents.
pub type File = (String, String);

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let ask = prompt::allowed();
    let given = |name: &str| options.value(name).map(str::to_owned);
    let (name, profile) = (options.word.clone(), given("--profile"));
    let size = given("--flash-size");
    let (target, board) = (given("--target"), given("--board"));
    // Everything that is there is checked before the first question, so that nobody answers for
    // a command that cannot work.
    match &name {
        Some(name) => check_name(name)?,
        None if ask => {}
        None => {
            let message = "the name is missing, such as in `auris new device`";
            return Err(Failure::usage(message));
        }
    }
    match &profile {
        Some(id) => {
            let profile = check_profile(id)?;
            if size.is_some() {
                profile.size(size.as_deref()).map_err(Failure::usage)?;
            }
        }
        None if ask => {
            if let Some(size) = &size
                && !PROFILES
                    .iter()
                    .any(|p| p.sizes.iter().any(|s| s.id == size))
            {
                let message = format!("no profile takes {size} of flash");
                return Err(Failure::usage(message));
            }
        }
        None => {
            return Err(Failure::usage(
                "--profile is missing. Use --profile nano, --profile lite or --profile micro",
            )
            .with_list(profile_list())
            .with_fields(vec![("profiles", profiles_json())]));
        }
    }
    let no_module = target.is_none() && board.is_none();
    if !(ask && no_module) {
        choose_target(TARGETS, target.as_deref(), board.as_deref())?;
    }
    let auris = auris_folder(options.value("--os-path"), ask)?;
    if let Some(name) = &name {
        check_free(name)?;
    }

    let asked = ask
        && (name.is_none()
            || profile.is_none()
            || no_module
            || (auris.is_some() && !options.has("--os-path")));
    let name = name.map_or_else(ask_name, Ok)?;
    let (profile, size) = match profile {
        Some(id) => (check_profile(&id)?, size),
        None => ask_profile(size)?,
    };
    let (target, board) = if no_module {
        ask_module()?
    } else {
        (target, board)
    };
    let (target, chip) = choose_target(TARGETS, target.as_deref(), board.as_deref())?;
    let flash = flash_kib(value(
        find(TARGETS, target).unwrap_or_default(),
        "flash_size",
    ));
    let size = choose_size(profile, size.as_deref(), target, flash.unwrap_or_default())?;
    // A profile with one size does not need it in the settings.
    let several = profile.sizes.len() > 1;
    let module = match &board {
        Some(board) => ["--board", board],
        None => ["--target", target],
    };
    let mut again = vec!["new", &name, "--profile", profile.id];
    if several {
        again.extend(["--flash-size", size.id]);
    }
    again.extend(module);
    if let Some(path) = &auris {
        again.extend(["--os-path", path]);
    }

    let folder = Path::new(&name);
    let (board, board_file) = match &board {
        Some(id) => (id.clone(), known_board(id)),
        None => (name.clone(), empty_board(&name, target)),
    };
    let board = format!("boards/{board}.toml");
    let size_line = match several {
        true => format!("flash_size = \"{}\"\n", size.id),
        false => String::new(),
    };
    let manifest = MANIFEST
        .replace("{name}", &name)
        .replace("{chip}", chip)
        .replace("{auris}", &dependency(auris.as_deref()))
        .replace(
            "{device}",
            &device_crate::new_entry(&dependency(auris.as_deref())),
        );
    let files: [File; 9] = [
        ("Cargo.toml".into(), manifest),
        ("Cargo.lock".into(), LOCKFILE.into()),
        (
            "auris.toml".into(),
            format!(
                "schema = 1\n\n[app]\nprofile = \"{}\"\n{size_line}board = \"{board}\"\n",
                profile.id
            ),
        ),
        (board.clone(), board_file),
        ("build.rs".into(), BUILD.into()),
        (".cargo/config.toml".into(), CARGO_CONFIG.into()),
        (
            "rust-toolchain.toml".into(),
            toolchain(&Wanted::release(Tool::Compiler)),
        ),
        ("src/main.rs".into(), MAIN.into()),
        (".gitignore".into(), "/target\n".into()),
    ];
    write_project(folder, &files)?;

    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(&name)),
            ("profile", string(profile.id)),
            ("flash_size", string(size.id)),
            ("target", string(target)),
            ("board", string(&board)),
            ("files", array(files.iter().map(|(path, _)| string(path)))),
        ]));
    }
    let text = format!(
        "Created {name}\n  profile  {}\n  target   {target}\n  board    {board}",
        profile.with_size(size)
    );
    if !ui::is_shown() {
        return Ok(format!("{text}\nNext: cd {name} && auris build"));
    }
    let mut text = ui::result(&text);
    if asked {
        text += &format!("\nThe same without questions:\n  {}", ui::command(&again));
    }
    let flash = ui::command(&["flash", "--monitor"]);
    Ok(text + &format!("\nNext:\n  cd {name}\n  {flash}"))
}

/// A board file without any wiring.
pub fn empty_board(name: &str, target: &str) -> String {
    format!(
        "# No wiring yet. docs/board-files.md in the Auris repository describes this file.\nschema = 1\n\n[board]\nname = \"{name}\"\ntarget = \"{target}\"\n"
    )
}

/// The file of a board that `choose_target` has accepted.
pub fn known_board(id: &str) -> String {
    find(BOARDS, id).unwrap_or_default().to_owned()
}

/// Names that Cargo refuses, or accepts with a warning, beside the words of Rust.
#[rustfmt::skip]
const RESERVED: &[&str] = &[
    // Rust's own libraries.
    "alloc", "compiler_builtins", "core", "panic_abort", "panic_unwind", "proc-macro",
    "proc_macro", "std", "std_detect", "test",
    // Folders that Cargo makes.
    "build", "deps", "examples", "incremental",
];

/// No file on Windows can have one of these names, with any ending.
#[rustfmt::skip]
const WINDOWS_DEVICES: &[&str] = &[
    "aux", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "con",
    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9", "nul", "prn",
];

/// Whether every system can have a file with this name. `what` is what gets the name.
pub fn check_file_name(name: &str, what: &str) -> Result<(), Failure> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(allowed) {
        return Err(Failure::usage(format!(
            "{name:?} cannot be a {what} name. Start with a letter from a to z, and use only a to z, 0 to 9, - and _"
        )));
    }
    if WINDOWS_DEVICES.contains(&name) {
        return Err(Failure::usage(format!(
            "{name} cannot be a {what} name, because Windows uses it. Choose another name, such as {name}-1"
        )));
    }
    Ok(())
}

fn check_name(name: &str) -> Result<(), Failure> {
    check_crate_name(name, "project", "app")
}

/// `what` is what gets the name, and `ending` makes another one of a name that is refused.
pub fn check_crate_name(name: &str, what: &str, ending: &str) -> Result<(), Failure> {
    check_file_name(name, what)?;
    if name == "auris" || name == "auris-os" {
        return Err(Failure::usage(format!(
            "{name} cannot be a {what} name, because the system itself has it. Choose another name, such as auris-{ending}"
        )));
    }
    if RESERVED.contains(&name) || auris_board::KEYWORDS.contains(&name) {
        return Err(Failure::usage(format!(
            "{name} cannot be a {what} name, because Rust or Cargo uses it. Choose another name, such as {name}-{ending}"
        )));
    }
    Ok(())
}

fn check_profile(id: &str) -> Result<&'static Profile, Failure> {
    let hint = match PROFILES.iter().any(|p| p.id == id) {
        true => String::new(),
        false => did_you_mean(id, PROFILES.iter().map(|p| p.id)),
    };
    auris_board::profile(id)
        .map_err(|e| Failure::usage(format!("{e}{}", hint.replacen(' ', ". ", 1))))
}

/// The size that was given, or the largest that the target has.
fn choose_size(
    profile: &'static Profile,
    given: Option<&str>,
    target: &str,
    target_kib: u32,
) -> Result<&'static FlashSize, Failure> {
    let size = match given {
        Some(_) => Some(profile.size(given).map_err(Failure::usage)?),
        None => profile.sizes.iter().find(|s| s.kib <= target_kib),
    };
    size.filter(|s| s.kib <= target_kib).ok_or_else(|| {
        let what = given.map_or("any size of it", |size| size);
        Failure::usage(format!(
            "the target {target} has {target_kib} KiB of flash, which is not enough for the profile {} with {what}",
            profile.id
        ))
    })
}

fn profile_list() -> String {
    let mut list = String::from("Profiles, with their planned budget for the whole flash:");
    for (i, p) in PROFILES.iter().enumerate() {
        let state = if p.works() { "" } else { "planned" };
        let line = format!("\n  {}  {:<10}  {:<14}  {state}", i + 1, p.id, p.flash);
        list += line.trim_end();
    }
    list
}

fn profiles_json() -> String {
    array(PROFILES.iter().map(|p| {
        object(&[
            ("id", string(p.id)),
            ("flash", string(p.flash)),
            ("flash_sizes", array(p.sizes.iter().map(|s| string(s.id)))),
            ("available", p.works().to_string()),
        ])
    }))
}

/// Every board, with its name and target.
pub fn boards() -> Vec<(String, String)> {
    let about = |file| format!("{}, with {}", value(file, "name"), value(file, "target"));
    let boards = BOARDS.iter();
    boards
        .map(|(id, file)| ((*id).into(), about(file)))
        .collect()
}

pub fn targets() -> Vec<(String, String)> {
    let about = "another board with this module, no wiring yet";
    let targets = TARGETS.iter();
    targets
        .map(|(id, _)| ((*id).into(), about.into()))
        .collect()
}

fn ask_name() -> Result<String, Failure> {
    prompt::text("What is the project called?", "device", |name| {
        check_name(name)?;
        check_free(name)
    })
}

/// Also asks for the size, if the profile has several and none was given.
fn ask_profile(size: Option<String>) -> Result<(&'static Profile, Option<String>), Failure> {
    let items: Vec<_> = PROFILES
        .iter()
        .map(|p| {
            let state = if p.works() { "" } else { ", planned" };
            (
                p.id,
                p.id.to_owned(),
                format!("{} of flash{state}", p.flash),
            )
        })
        .collect();
    // Most boards that work have enough for it.
    let first = Some("micro");
    loop {
        let id = prompt::select("How much flash may it take?", &items, first)?;
        let profile = match check_profile(id) {
            Ok(profile) => profile,
            Err(planned) => {
                print_error(planned.message());
                continue;
            }
        };
        if size.is_some() {
            match profile.size(size.as_deref()) {
                Ok(_) => return Ok((profile, size)),
                Err(e) => print_error(&e),
            }
            continue;
        }
        if profile.sizes.len() == 1 {
            return Ok((profile, None));
        }
        let sizes: Vec<_> = profile
            .sizes
            .iter()
            .map(|s| (s.id, s.id.to_owned(), String::new()))
            .collect();
        let size = prompt::select("How large is that flash?", &sizes, None)?;
        return Ok((profile, Some(size.to_owned())));
    }
}

/// Returns a target or a board, as if it came from an option.
pub fn ask_module() -> Result<(Option<String>, Option<String>), Failure> {
    let boards = boards().into_iter();
    let boards = boards.map(|(id, about)| ((None, Some(id.clone())), id, about));
    let targets = targets().into_iter();
    let targets = targets.map(|(id, about)| ((Some(id.clone()), None), id, about));
    let items: Vec<_> = boards.chain(targets).collect();
    prompt::select("Which board do you have?", &items, None)
}

/// Returns the target ID and its chip.
pub fn choose_target(
    targets: &[(&'static str, &'static str)],
    target: Option<&str>,
    board: Option<&str>,
) -> Result<(&'static str, &'static str), Failure> {
    let from_board = board.map(board_target).transpose()?;
    let id = match (target, from_board) {
        (Some(target), Some(from_board))
            if target != from_board && find(targets, target).is_some() =>
        {
            return Err(Failure::usage(format!(
                "the board {} has the target {from_board}, but --target says {target}. Leave out --target",
                board.unwrap_or_default()
            )));
        }
        (Some(target), _) => target,
        (None, Some(from_board)) => from_board,
        (None, None) => {
            return Err(Failure::usage(format!(
                "--target is missing. The targets are: {}",
                ids(targets)
            )));
        }
    };
    if let Some((id, file)) = targets.iter().find(|(known, _)| *known == id) {
        return Ok((id, value(file, "chip")));
    }
    Err(Failure::usage(if find(BOARDS, id).is_some() {
        format!("{id} is a board, not a target. Use --board {id} instead of --target")
    } else {
        format!(
            "there is no target {id}.{} The targets are: {}",
            did_you_mean(id, targets.iter().map(|t| t.0)),
            ids(targets)
        )
    }))
}

fn board_target(id: &str) -> Result<&'static str, Failure> {
    if let Some(file) = find(BOARDS, id) {
        return Ok(value(file, "target"));
    }
    Err(Failure::usage(if is_target(id) {
        format!("{id} is a target, not a board. Use --target {id} instead of --board")
    } else {
        format!(
            "there is no board {id}.{} The boards are: {}",
            did_you_mean(id, BOARDS.iter().map(|b| b.0)),
            ids(BOARDS)
        )
    }))
}

fn is_target(id: &str) -> bool {
    find(TARGETS, id).is_some()
}

fn find(files: &[(&str, &'static str)], id: &str) -> Option<&'static str> {
    files.iter().find(|(known, _)| *known == id).map(|f| f.1)
}

fn ids(files: &[(&str, &str)]) -> String {
    files.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")
}

/// Reads a text value from one of our own target and board files, which are simple enough
/// for this. A test covers every file.
fn value(file: &'static str, key: &str) -> &'static str {
    file.lines()
        .filter_map(|line| line.split_once(" = "))
        .find(|(k, _)| *k == key)
        .map_or("", |(_, value)| value.trim_matches('"'))
}

/// Where Cargo gets Auris: from a local copy, or else from the release of this command.
fn dependency(path: Option<&str>) -> String {
    dependency_on("crates/auris", path)
}

/// As [`dependency`], for the package of Auris in this folder of the repository.
pub fn dependency_on(folder: &str, path: Option<&str>) -> String {
    match path {
        Some(path) => format!("path = {}", string(&format!("{path}/{folder}"))),
        None => format!(
            "git = \"{REPOSITORY}\", tag = \"v{}\"",
            env!("CARGO_PKG_VERSION")
        ),
    }
}

/// The folder of the Auris repository, or nothing for a release. Only one can work, so a person
/// at a terminal does not have to name it.
pub fn auris_folder(os_path: Option<&str>, ask: bool) -> Result<Option<String>, Failure> {
    let Some(built_from) = BUILT_FROM.map(Path::new) else {
        return match os_path {
            None => Ok(None),
            Some(path) => Err(Failure::usage(format!(
                "this command is a release, and works only with its own version of Auris. For the copy in {path}, run `cargo build -p auris-cli` there and use the command from its target folder"
            ))),
        };
    };
    let folder = match os_path {
        Some(os_path) => {
            let given = Path::new(os_path)
                .canonicalize()
                .map_err(|e| Failure::usage(format!("cannot open --os-path {os_path}: {e}")))?;
            same_checkout(&given, built_from)?
        }
        None if ask => own_checkout(built_from)?,
        None => {
            return Err(Failure::usage(
                "this command is not a release, so a project needs a local copy of Auris. Add --os-path with the folder of the Auris repository that this command was built from",
            ));
        }
    };
    match folder.to_str() {
        Some(path) => Ok(Some(without_prefix(path).to_owned())),
        None => Err(Failure::usage(
            "the path of the Auris repository is not valid UTF-8 text. Move it to another folder",
        )),
    }
}

/// Windows puts `\\?\` before a path that it has looked up, which Cargo does not take.
fn without_prefix(path: &str) -> &str {
    match path.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => rest,
        _ => path,
    }
}

fn own_checkout(built_from: &Path) -> Result<PathBuf, Failure> {
    built_from.canonicalize().map_err(|_| {
        Failure::usage(format!(
            "the folder that this command was built from is gone. Get the repository from {REPOSITORY}, and run `cargo build -p auris-cli` there"
        ))
    })
}

/// The project gets files that are built into this command, so they have to fit the system.
fn same_checkout(given: &Path, built_from: &Path) -> Result<PathBuf, Failure> {
    match built_from.canonicalize() {
        Ok(built_from) if built_from == given => Ok(built_from),
        Ok(built_from) => Err(Failure::usage(format!(
            "this command was built from {}, not from {}. Use that folder, or build the command from the other one: run `cargo build -p auris-cli` there",
            built_from.display(),
            given.display()
        ))),
        Err(_) => Err(Failure::usage(format!(
            "the folder that this command was built from is gone. Build it again: run `cargo build -p auris-cli` in {}",
            given.display()
        ))),
    }
}

pub fn check_free(name: &str) -> Result<(), Failure> {
    match Path::new(name).symlink_metadata() {
        Ok(_) => Err(exists(name)),
        Err(_) => Ok(()),
    }
}

pub fn exists(name: &str) -> Failure {
    Failure::usage(format!(
        "{name} exists already. Choose another name, or remove it first"
    ))
}

/// Writes all files into a new folder, or leaves nothing behind.
pub fn write_project(folder: &Path, files: &[File]) -> Result<(), Failure> {
    let failed = |e: io::Error| Failure::failed(format!("cannot create {}: {e}", folder.display()));
    fs::create_dir(folder).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => exists(&folder.display().to_string()),
        _ => failed(e),
    })?;
    let written = files.iter().try_for_each(|(path, contents)| {
        let path = folder.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, contents)
    });
    written.map_err(|e| match fs::remove_dir_all(folder) {
        Ok(()) => failed(e),
        Err(_) => Failure::failed(format!(
            "cannot create {0}: {e}. Remove the unfinished folder {0}",
            folder.display()
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message<T>(result: Result<T, Failure>) -> String {
        match result {
            Ok(_) => panic!("this has to fail"),
            Err(failure) => format!("{failure:?}"),
        }
    }

    #[test]
    fn a_board_and_a_target_that_disagree_are_refused() {
        // There is only one real target so far.
        let targets = [TARGETS[0], ("other", "")];
        let result = choose_target(&targets, Some("other"), Some("esp32-devkit-v1"));
        assert!(message(result).contains("has the target esp32-wroom-32, but --target says other"));
    }

    /// There is no smaller target so far.
    #[test]
    fn the_size_never_exceeds_the_target() {
        let lite = auris_board::profile("lite").unwrap();
        let size = |given, kib| choose_size(lite, given, "module", kib).map(|s| s.id);
        for (given, kib, expected) in [
            (None, 4096, "1MB"),
            (None, 1024, "1MB"),
            (None, 1023, "512KB"),
            (None, 512, "512KB"),
            (Some("512KB"), 4096, "512KB"),
            (Some("1MB"), 1024, "1MB"),
        ] {
            assert_eq!(size(given, kib).ok(), Some(expected));
        }
        for (given, kib, expected) in [
            (
                None,
                511,
                "has 511 KiB of flash, which is not enough for the profile lite with any",
            ),
            (Some("1MB"), 512, "not enough for the profile lite with 1MB"),
            (
                Some("2MB"),
                4096,
                "the profile lite takes 1MB or 512KB of flash, not 2MB",
            ),
        ] {
            assert!(message(size(given, kib)).contains(expected));
        }
    }

    #[test]
    fn every_target_and_board_file_is_known_and_complete() {
        let names = |folder: &str| {
            let mut names: Vec<_> = fs::read_dir(Path::new(BUILT_FROM.unwrap()).join(folder))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .filter(|name| !name.starts_with('.'))
                .map(|name| name.trim_end_matches(".toml").to_owned())
                .collect();
            names.sort();
            names.join(", ")
        };
        assert_eq!(names("targets"), ids(TARGETS));
        assert_eq!(names("boards"), ids(BOARDS));
        for (id, file) in TARGETS {
            // The settings of a project are for this chip only.
            assert_eq!(value(file, "chip"), "esp32", "{id}");
        }
        for (id, file) in BOARDS {
            assert!(is_target(value(file, "target")), "{id}");
        }
    }

    /// Cargo takes these settings only from the project, so they are copied.
    #[test]
    fn the_template_has_the_optimisation_settings_of_this_repository() {
        let settings = |text: &str| {
            let lines = text.lines().map(str::trim);
            let start = lines.skip_while(|line| *line != "[profile.release]");
            start
                .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("trim-paths"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let ours = settings(include_str!("../../../Cargo.toml"));
        assert!(ours.len() > 5, "{ours:?}");
        assert_eq!(settings(MANIFEST), ours);
    }

    #[test]
    fn another_checkout_is_refused() {
        let built_from = Path::new(BUILT_FROM.unwrap());
        let ours = built_from.canonicalize().unwrap();
        assert_eq!(same_checkout(&ours, built_from).unwrap(), ours);
        assert!(message(same_checkout(Path::new("/"), &ours)).contains("was built from"));
        assert!(message(same_checkout(&ours, Path::new("/no/such"))).contains("is gone"));
        assert_eq!(own_checkout(built_from).unwrap(), ours);
        assert!(message(own_checkout(Path::new("/no/such"))).contains("Get the repository from"));
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let folder = env::temp_dir().join(format!("auris-write-{}", std::process::id()));
        // The second file needs the first one to be a folder.
        let files = [("a".into(), "1".into()), ("a/b".into(), "2".into())];
        assert!(message(write_project(&folder, &files)).contains("code: 1"));
        assert!(!folder.exists());
    }
}
