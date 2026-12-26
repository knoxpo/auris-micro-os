//! `auris new`: checks everything first, then writes the project.

use std::{
    env, fs,
    io::{self, BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
};

use crate::output::{Failure, array, object, string};

/// The repository that this command was built from.
const BUILT_FROM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct Profile {
    id: &'static str,
    /// Planned budget for the whole flash.
    flash: &'static str,
    works: bool,
}

const fn profile(id: &'static str, flash: &'static str, works: bool) -> Profile {
    Profile { id, flash, works }
}

const PROFILES: [Profile; 5] = [
    profile("nano", "32-256 KiB", false),
    profile("lite", "512 KiB-1 MiB", false),
    profile("micro", "2 MiB", true),
    profile("micro-plus", "4-16 MiB", false),
    profile("edge", "32 MiB or more", false),
];

/// ID and file.
const TARGETS: &[(&str, &str)] = &[(
    "esp32-wroom-32",
    include_str!("../../../targets/esp32-wroom-32.toml"),
)];
const BOARDS: &[(&str, &str)] = &[(
    "esp32-devkit-v1",
    include_str!("../../../boards/esp32-devkit-v1/board.toml"),
)];

const MANIFEST: &str = include_str!("../template/Cargo.toml.in");
const LOCKFILE: &str = include_str!("../../../Cargo.lock");
const MAIN: &str = include_str!("../../../examples/esp32/hello/src/main.rs");
const BUILD: &str = include_str!("../../../examples/esp32/hello/build.rs");
const CARGO_CONFIG: &str = r#"[build]
target = "xtensa-esp32-none-elf"

[unstable]
build-std = ["core", "alloc"]
trim-paths = true
"#;
const TOOLCHAIN: &str = r#"# Espressif's Rust compiler. scripts/setup.sh in the Auris repository installs it.
[toolchain]
channel = "esp"
"#;

/// Path in the project, and contents.
type File = (String, String);

#[derive(Default)]
struct Options {
    name: Option<String>,
    profile: Option<String>,
    target: Option<String>,
    board: Option<String>,
    os_path: Option<String>,
}

/// Returns what to print.
pub fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let options = parse(args)?;
    let name = options
        .name
        .ok_or_else(|| Failure::usage("the name is missing, such as in `auris new device`"))?;
    check_name(&name)?;
    let interactive = !json && io::stdin().is_terminal() && io::stderr().is_terminal();
    match &options.profile {
        Some(id) => check_profile(id)?,
        None if interactive => {}
        None => {
            return Err(Failure::usage("--profile is missing. Use --profile micro")
                .with_profiles(profile_list(), profiles_json()));
        }
    }
    let (target, chip) =
        choose_target(TARGETS, options.target.as_deref(), options.board.as_deref())?;
    let auris = auris_package(options.os_path.as_deref())?;
    let folder = Path::new(&name);
    if folder.symlink_metadata().is_ok() {
        return Err(exists(&name));
    }
    // Asked last, so that nobody answers a question for a command that cannot work.
    let profile = match options.profile {
        Some(id) => id,
        None => ask_profile(&mut io::stdin().lock(), &mut io::stderr())?,
    };

    let (board, board_file) = match options.board {
        Some(id) => {
            let file = find(BOARDS, &id).unwrap_or_default().to_owned();
            (id, file)
        }
        None => (
            name.clone(),
            format!("# No wiring yet.\n[board]\nname = \"{name}\"\ntarget = \"{target}\"\n"),
        ),
    };
    let board = format!("boards/{board}.toml");
    let manifest = MANIFEST
        .replace("{name}", &name)
        .replace("{chip}", chip)
        .replace("{auris_path}", &string(&auris));
    let files: [File; 9] = [
        ("Cargo.toml".into(), manifest),
        ("Cargo.lock".into(), LOCKFILE.into()),
        (
            "auris.toml".into(),
            format!("schema = 1\n\n[app]\nprofile = \"{profile}\"\nboard = \"{board}\"\n"),
        ),
        (board.clone(), board_file),
        ("build.rs".into(), BUILD.into()),
        (".cargo/config.toml".into(), CARGO_CONFIG.into()),
        ("rust-toolchain.toml".into(), TOOLCHAIN.into()),
        ("src/main.rs".into(), MAIN.into()),
        (".gitignore".into(), "/target\n".into()),
    ];
    write_project(folder, &files)?;

    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(&name)),
            ("profile", string(&profile)),
            ("target", string(target)),
            ("board", string(&board)),
            ("files", array(files.iter().map(|(path, _)| string(path)))),
        ]));
    }
    Ok(format!(
        "Created {name}\n  profile  {profile}\n  target   {target}\n  board    {board}\nNext: cd {name} && cargo build --release"
    ))
}

fn parse(args: &[String]) -> Result<Options, Failure> {
    let mut options = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--json" {
            continue;
        }
        if !arg.starts_with('-') {
            if let Some(name) = &options.name {
                return Err(Failure::usage(format!(
                    "`new` takes one name, but got {name} and {arg}"
                )));
            }
            options.name = Some(arg.clone());
            continue;
        }
        let (option, value) = match arg.split_once('=') {
            Some((option, value)) => (option, Some(value.to_owned())),
            None => (arg.as_str(), None),
        };
        let field = match option {
            "--profile" => &mut options.profile,
            "--target" => &mut options.target,
            "--board" => &mut options.board,
            "--os-path" => &mut options.os_path,
            _ => {
                return Err(Failure::usage(format!(
                    "`new` has no option {option}. See auris --help"
                )));
            }
        };
        let value = value
            .or_else(|| args.next_if_value())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| Failure::usage(format!("{option} needs a value")))?;
        if field.replace(value).is_some() {
            return Err(Failure::usage(format!("{option} is there twice")));
        }
    }
    Ok(options)
}

/// Takes the next argument, unless it is another option.
trait NextValue {
    fn next_if_value(&mut self) -> Option<String>;
}

impl NextValue for std::slice::Iter<'_, String> {
    fn next_if_value(&mut self) -> Option<String> {
        let value = self.as_slice().first().filter(|v| !v.starts_with('-'))?;
        self.next();
        Some(value.clone())
    }
}

/// Names that Cargo refuses, or accepts with a warning.
#[rustfmt::skip]
const RESERVED: &[&str] = &[
    // Rust keywords.
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
    // Rust's own libraries.
    "alloc", "compiler_builtins", "core", "panic_abort", "panic_unwind", "proc-macro",
    "proc_macro", "std", "std_detect", "test",
    // Folders that Cargo makes.
    "build", "deps", "examples", "incremental",
    // Windows devices.
    "aux", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "con",
    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9", "nul", "prn",
];

fn check_name(name: &str) -> Result<(), Failure> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(allowed) {
        return Err(Failure::usage(format!(
            "{name:?} cannot be a project name. Start with a letter from a to z, and use only a to z, 0 to 9, - and _"
        )));
    }
    if RESERVED.contains(&name) {
        return Err(Failure::usage(format!(
            "{name} cannot be a project name, because Rust, Cargo or Windows uses it. Choose another name, such as {name}-app"
        )));
    }
    Ok(())
}

fn check_profile(id: &str) -> Result<(), Failure> {
    match PROFILES.iter().find(|p| p.id == id) {
        Some(p) if p.works => Ok(()),
        Some(_) => Err(Failure::usage(format!(
            "the profile {id} is planned and does not work yet. Use --profile micro"
        ))),
        None => {
            let ids: Vec<_> = PROFILES.iter().map(|p| p.id).collect();
            Err(Failure::usage(format!(
                "there is no profile {id}. The profiles are {}. Only micro works so far",
                ids.join(", ")
            )))
        }
    }
}

fn profile_list() -> String {
    let mut list = String::from("Profiles, with their planned budget for the whole flash:");
    for (i, p) in PROFILES.iter().enumerate() {
        let state = if p.works { "" } else { "planned" };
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
            ("available", p.works.to_string()),
        ])
    }))
}

/// Shows the list and takes a number or an ID.
fn ask_profile(input: &mut impl BufRead, output: &mut impl Write) -> Result<String, Failure> {
    let failed = |e: io::Error| Failure::failed(format!("cannot ask for the profile: {e}"));
    write!(output, "{}\nProfile, as number or name: ", profile_list()).map_err(failed)?;
    output.flush().map_err(failed)?;
    let mut line = String::new();
    input.read_line(&mut line).map_err(failed)?;
    let answer = line.trim();
    if answer.is_empty() {
        return Err(Failure::usage("no profile chosen. Nothing was created"));
    }
    let id = answer
        .parse::<usize>()
        .ok()
        .and_then(|number| PROFILES.get(number.checked_sub(1)?))
        .map_or(answer, |p| p.id);
    check_profile(id)?;
    Ok(id.to_owned())
}

/// Returns the target ID and its chip.
fn choose_target(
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
        format!("there is no target {id}. The targets are: {}", ids(targets))
    }))
}

fn board_target(id: &str) -> Result<&'static str, Failure> {
    if let Some(file) = find(BOARDS, id) {
        return Ok(value(file, "target"));
    }
    Err(Failure::usage(if is_target(id) {
        format!("{id} is a target, not a board. Use --target {id} instead of --board")
    } else {
        format!("there is no board {id}. The boards are: {}", ids(BOARDS))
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

/// The folder of the `auris` package, for the manifest.
fn auris_package(os_path: Option<&str>) -> Result<String, Failure> {
    // The first release writes its tag here instead.
    let Some(os_path) = os_path else {
        return Err(Failure::usage(
            "Auris has no release yet, so a project needs a local copy of it. Add --os-path with the folder of the Auris repository that this command was built from",
        ));
    };
    let given = Path::new(os_path)
        .canonicalize()
        .map_err(|e| Failure::usage(format!("cannot open --os-path {os_path}: {e}")))?;
    let package = same_checkout(&given, Path::new(BUILT_FROM))?.join("crates/auris");
    match package.to_str() {
        Some(path) => Ok(path.to_owned()),
        None => Err(Failure::usage(
            "the path of the Auris repository is not valid UTF-8 text. Move it to another folder",
        )),
    }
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

fn exists(name: &str) -> Failure {
    Failure::usage(format!(
        "{name} exists already. Choose another name, or remove it first"
    ))
}

/// Writes all files into a new folder, or leaves nothing behind.
fn write_project(folder: &Path, files: &[File]) -> Result<(), Failure> {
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

    fn ask(answer: &str) -> Result<String, Failure> {
        let mut shown = Vec::new();
        let result = ask_profile(&mut answer.as_bytes(), &mut shown);
        let shown = String::from_utf8(shown).unwrap();
        assert!(PROFILES.iter().all(|p| shown.contains(p.id)), "{shown}");
        result
    }

    #[test]
    fn the_question_takes_a_number_or_a_name() {
        assert_eq!(ask("3\n").unwrap(), "micro");
        assert_eq!(ask(" micro \n").unwrap(), "micro");
        assert!(message(ask("1\n")).contains("nano is planned"));
        assert!(message(ask("0\n")).contains("no profile 0"));
        assert!(message(ask("6\n")).contains("no profile 6"));
        assert!(message(ask("\n")).contains("no profile chosen"));
        assert!(message(ask("")).contains("no profile chosen"));
    }

    #[test]
    fn a_board_and_a_target_that_disagree_are_refused() {
        // There is only one real target so far.
        let targets = [TARGETS[0], ("other", "")];
        let result = choose_target(&targets, Some("other"), Some("esp32-devkit-v1"));
        assert!(message(result).contains("has the target esp32-wroom-32, but --target says other"));
    }

    #[test]
    fn every_target_and_board_file_is_known_and_complete() {
        let names = |folder: &str| {
            let mut names: Vec<_> = fs::read_dir(Path::new(BUILT_FROM).join(folder))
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
        let ours = Path::new(BUILT_FROM).canonicalize().unwrap();
        assert_eq!(same_checkout(&ours, Path::new(BUILT_FROM)).unwrap(), ours);
        assert!(message(same_checkout(Path::new("/"), &ours)).contains("was built from"));
        assert!(message(same_checkout(&ours, Path::new("/no/such"))).contains("is gone"));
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
