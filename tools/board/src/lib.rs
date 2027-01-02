//! Reads the settings of a project, its board file and the target file, refuses wrong ones, and
//! makes the board module. `auris build` and the `auris::board!` macro both use this, so they
//! cannot disagree. The format is described in docs/board-files.md. The metadata of a package is in
//! docs/packages.md, and only `auris build` checks it.

mod check;
#[doc(hidden)]
pub mod classes;
mod clock;
mod dependencies;
mod drivers;
mod json;
mod module;
mod module_check;
mod package;
mod power;
mod profile;
mod rules;
mod shell;
mod sleep;
mod storage;
mod target;
mod toml;

use std::{cell::RefCell, fmt, fs, path::Path};

pub use check::{Board, Device, Outside};
use classes::{CLASSES, Classes};
pub use clock::Clock;
pub use dependencies::{Dependency, QUESTION, answer};
pub use package::{
    Binding, Choice, Interface, Kind, Module, Package, Part, check_c_code, check_packages,
};
pub use power::Power;
pub use profile::{FlashSize, PROFILES, Profile, profile};
pub use rules::{RULES, Rule};
pub use shell::Shell;
pub use sleep::Sleep;
pub use storage::{LOCK, Medium, Storage, Volume};
pub use target::{Target, flash_kib};
use toml::{File, Section};

pub const SETTINGS: &str = "auris.toml";
/// The setting that lets no package run code on this computer.
pub const BUILD_SCRIPTS: &str = "build_scripts";
/// The table with the version of espflash, if it is not the one of the release.
const TOOLS: &str = "tools";
const ESPFLASH: &str = "espflash";

/// ID and file.
pub const TARGETS: &[(&str, &str)] = &[(
    "esp32-wroom-32",
    include_str!("../../../targets/esp32-wroom-32.toml"),
)];

/// Words that Rust keeps for itself.
#[rustfmt::skip]
pub const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Whether this is a package of Auris that drives a device. Every program compiles all of them, and
/// the linker keeps those that the board file names.
pub fn is_driver(package: &str) -> bool {
    drivers::DRIVERS.iter().any(|d| d.name == package)
}

const SERVICES: &[&str] = &[
    "ble",
    "update",
    "storage",
    "diagnostics",
    "clock",
    "power",
    "shell",
    "sleep",
];
/// The others are planned, and their names are known so that the message can say it.
const BUILT: [&str; 4] = ["clock", "power", "shell", "sleep"];

/// What is wrong, or only worth a warning, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: Option<usize>,
    /// Such as HW-001. Faults in the format itself have none.
    pub code: Option<&'static str>,
    /// The reason and the fix.
    pub text: String,
}

/// Text of somebody else for a screen. Characters that move the cursor, hide text or turn its
/// direction become visible, so that nobody can write lines of their own into a list.
pub fn visible(text: &str) -> String {
    let hides = |c: char| {
        let more = [
            '\u{ad}'..='\u{ad}',
            '\u{61c}'..='\u{61c}',
            '\u{180e}'..='\u{180e}',
            '\u{200b}'..='\u{200f}',
            '\u{2028}'..='\u{202e}',
            '\u{2060}'..='\u{206f}',
            '\u{feff}'..='\u{feff}',
            '\u{e0000}'..='\u{e007f}',
        ];
        c.is_control() || more.iter().any(|range| range.contains(&c))
    };
    let mut out = String::new();
    for c in text.chars() {
        if hides(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:", visible(&self.file))?;
        if let Some(line) = self.line {
            write!(f, "{line}:")?;
        }
        if let Some(code) = self.code {
            write!(f, " {code}:")?;
        }
        // The text can have words of a package in it.
        for (number, line) in self.text.split('\n').enumerate() {
            let before = if number == 0 { " " } else { "\n" };
            write!(f, "{before}{}", visible(line))?;
        }
        Ok(())
    }
}

/// One line for each.
pub fn lines(problems: &[Problem]) -> String {
    let lines: Vec<_> = problems.iter().map(Problem::to_string).collect();
    lines.join("\n")
}

/// Why a project cannot be used. The warnings are there too, so that nobody finds them only after
/// the problems are gone.
#[derive(Debug)]
pub struct Refused {
    pub problems: Vec<Problem>,
    pub warnings: Vec<Problem>,
}

/// The files of a project that passed every check.
#[derive(Debug)]
pub struct Project {
    pub profile: &'static Profile,
    /// How much of the target's flash the profile may use.
    pub flash_size: &'static FlashSize,
    /// Whether the settings say `build_scripts = "refuse"`. Only `auris add` and `auris build` can
    /// follow that.
    pub refuses_build_scripts: bool,
    /// The paths of all files that were read, as in the settings.
    pub files: Vec<String>,
    /// Path of the board file, as in the settings.
    pub board_file: String,
    pub board: Board,
    pub target: Target,
    pub storage: Storage,
    /// What a release makes of the shell. None if nobody has decided it.
    pub shell: Option<Shell>,
    pub warnings: Vec<Problem>,
}

impl Project {
    /// The profile for people, such as `micro` or `lite with 1MB of flash`.
    pub fn profile_name(&self) -> String {
        self.profile.with_size(self.flash_size)
    }

    /// What only the finished program can show: it lacks something without which a setting does nothing.
    /// `sleeps` and `sets_time` say whether any code in it does that.
    pub fn missing(&self, sleeps: bool, sets_time: bool) -> Vec<Problem> {
        let mut texts = Vec::new();
        if let Some(sleep) = &self.board.sleep
            && !sleep.light
            && !sleep.is_by_itself()
            && !sleeps
        {
            texts.push("this device never sleeps. With mode = \"deep\", and neither after nor off_at, the program has to call sleep::now, and it does not");
        }
        if self.board.clock.is_some() && !sets_time {
            texts.push(match self.board.sleep.as_ref().is_some_and(|sleep| !sleep.times.is_empty()) {
                true => "this device never knows the time, so it never wakes, goes off or comes on at a time of day. Nothing in the program sets the clock. Add a call of clock::offer. In a development build, a thread with clock::over_cable or the shell works too, and in a release only a signed shell",
                false => "this device never knows the time, because nothing in the program sets the clock. Add a call of clock::offer. In a development build, a thread with clock::over_cable or the shell works too, and in a release only a signed shell",
            });
        }
        let problem = |text: &str| Problem {
            file: SETTINGS.to_owned(),
            line: None,
            code: None,
            text: text.to_owned(),
        };
        texts.into_iter().map(problem).collect()
    }

    /// The board module as Rust code.
    pub fn module(&self) -> String {
        module::code(&self.board, &self.board_file)
    }
}

/// Finds the packages of a project that is built for this target.
pub type Ask<'a> = dyn Fn(&Target) -> Result<Vec<Dependency>, String> + 'a;

/// Where everything comes from.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    /// Reads a file of the project, or one with a full path.
    pub open: &'a dyn Fn(&str) -> Result<String, String>,
    /// ID and file of each.
    pub targets: &'a [(&'a str, &'a str)],
    /// The packages that the project names. Called only if a device has a driver that is not in Auris.
    /// Without it, such devices are left out.
    pub dependencies: Option<&'a Ask<'a>>,
    #[doc(hidden)]
    pub classes: &'a Classes,
}

impl<'a> Sources<'a> {
    /// With the targets of Auris.
    pub fn new(
        open: &'a dyn Fn(&str) -> Result<String, String>,
        dependencies: &'a Ask<'a>,
    ) -> Self {
        Self {
            open,
            targets: TARGETS,
            dependencies: Some(dependencies),
            classes: &CLASSES,
        }
    }
}

/// Reads and checks the project in this folder. Asks Cargo if a device has a driver that is not in Auris.
pub fn read(folder: &Path) -> Result<Project, Refused> {
    let open = |file: &str| fs::read_to_string(folder.join(file)).map_err(|e| e.to_string());
    let ask = |target: &Target| dependencies::ask(folder, target.triple());
    read_from(&Sources::new(&open, &ask))
}

/// As [`read`], but a device whose driver is not in Auris is left out. For whoever adds that driver.
pub fn read_without_packages(folder: &Path) -> Result<Project, Refused> {
    let open = |file: &str| fs::read_to_string(folder.join(file)).map_err(|e| e.to_string());
    read_from(&Sources {
        dependencies: None,
        ..Sources::new(&open, &|_| Ok(Vec::new()))
    })
}

/// As [`read`], with another source of files and other targets, and without any package.
pub fn read_with(
    open: impl Fn(&str) -> Result<String, String>,
    targets: &[(&str, &str)],
) -> Result<Project, Refused> {
    read_from(&Sources {
        targets,
        ..Sources::new(&open, &|_| Ok(Vec::new()))
    })
}

/// As [`read`], with everything from these sources.
pub fn read_from(sources: &Sources) -> Result<Project, Refused> {
    let files = RefCell::new(Vec::new());
    let open = |file: &str| {
        files.borrow_mut().push(file.to_owned());
        (sources.open)(file)
    };
    let sources = &Sources {
        open: &open,
        ..*sources
    };
    let one = |problem| Refused {
        problems: vec![problem],
        warnings: Vec::new(),
    };
    let settings = File::open(SETTINGS, open).map_err(one)?;
    let root = settings.root();
    root.only(&[
        "schema",
        BUILD_SCRIPTS,
        "app",
        "services",
        storage::TABLE,
        TOOLS,
    ])
    .map_err(one)?;
    if root.has(TOOLS) {
        espflash(&root).map_err(one)?;
    }
    let refuses_build_scripts = root.has(BUILD_SCRIPTS);
    if refuses_build_scripts {
        check_build_scripts(&root).map_err(one)?;
    }
    let app = root.table("app").map_err(one)?;
    app.only(&["profile", "flash_size", "board"]).map_err(one)?;
    let id = app.text("profile").map_err(one)?;
    let profile = profile(id).map_err(|text| one(app.problem("profile", None, text)))?;
    let (key, size) = if app.has("flash_size") {
        ("flash_size", Some(app.text("flash_size").map_err(one)?))
    } else {
        ("profile", None)
    };
    let flash_size = profile.size(size);
    let flash_size = flash_size.map_err(|text| one(app.problem(key, None, text)))?;

    let mut problems = Vec::new();
    let (mut clock, mut power, mut shell, mut sleep) = (None, None, None, None);
    if root.has("services") {
        let services = root.table("services").map_err(one)?;
        services.only(SERVICES).map_err(one)?;
        if services.has("clock") {
            let section = services.table("clock").map_err(one)?;
            match Clock::read(&section) {
                Ok(found) => clock = Some((section, found)),
                Err(problem) => problems.push(problem),
            }
        }
        if services.has("power") {
            let section = services.table("power").map_err(one)?;
            match Power::read(&section) {
                Ok(found) => power = Some((section, found)),
                Err(problem) => problems.push(problem),
            }
        }
        if services.has("shell") {
            let section = services.table("shell").map_err(one)?;
            match Shell::read(&section) {
                Ok(found) => shell = found,
                Err(problem) => problems.push(problem),
            }
        }
        if services.has("sleep") {
            let section = services.table("sleep").map_err(one)?;
            match Sleep::read(&section, clock.as_ref().map(|(_, clock)| clock)) {
                Ok(found) => sleep = Some((section, found)),
                Err(problem) => problems.push(problem),
            }
        }
        let planned = services.keys().filter(|name| !BUILT.contains(name));
        problems.extend(planned.map(|name| {
            let text = match name {
                storage::TABLE => {
                    "storage is no service. Write a table for each volume, such as [storage.data]"
                        .to_owned()
                }
                _ => format!("the service {name} is planned and does not work yet. Remove it"),
            };
            services.problem(name, None, text)
        }));
    }

    let board_file = app.text("board").map_err(one)?;
    let (file, target) = board_and_target(board_file, sources).map_err(one)?;
    if target.flash_kib < flash_size.kib {
        let text = format!(
            "the profile {} needs {} KiB of flash, but {} has {} KiB. Choose a smaller {} or another target",
            profile.id,
            flash_size.kib,
            target.id,
            target.flash_kib,
            key.replace('_', " ")
        );
        problems.push(app.problem(key, Some("HW-008"), text));
    }
    let mut storage = Storage::default();
    if root.has(storage::TABLE) {
        // A chip that is smaller has nothing behind the profile.
        let room = match target.flash_kib >= flash_size.kib + flash_size.volumes_kib {
            true => flash_size.volumes_kib,
            false => 0,
        };
        let section = root.table(storage::TABLE).map_err(one)?;
        match Storage::read(&section, room, open) {
            Ok(found) => storage = found,
            Err(found) => problems.extend(found),
        }
    }

    let mut warnings = Vec::new();
    let signed_shell = matches!(shell, Some(Shell::Signed { .. }));
    let mut board = check::board(
        &file,
        sources,
        &target,
        signed_shell,
        &mut problems,
        &mut warnings,
    );
    // A device that was refused is not in the board, and would look like a missing one.
    if let (Some(board), true) = (&mut board, problems.is_empty()) {
        if let Some((section, clock)) = clock {
            clock.check(&section, &mut warnings);
            board.clock = Some(clock);
        }
        if let Some((section, power)) = power {
            problems.extend(power.check(&section, board, &mut warnings).err());
            board.power = Some(power);
        }
        if let Some((section, mut sleep)) = sleep {
            problems.extend(sleep.check(
                &section,
                &file,
                board_file,
                board,
                &target,
                &mut warnings,
            ));
            board.sleep = Some(sleep);
        }
    }
    match board {
        Some(board) if problems.is_empty() => Ok(Project {
            profile,
            flash_size,
            refuses_build_scripts,
            files: files.take(),
            board_file: board_file.to_owned(),
            board,
            target,
            storage,
            shell,
            warnings,
        }),
        _ => Err(Refused { problems, warnings }),
    }
}

/// The version of espflash that the settings name. Only for a project that needs another one than its
/// release of Auris. A path or a name would mean something else on each computer.
fn espflash(root: &Section) -> Result<String, Problem> {
    let tools = root.table(TOOLS)?;
    tools.only(&[ESPFLASH])?;
    let number = tools.text(ESPFLASH)?;
    let fits = |c: char| c.is_ascii_alphanumeric() || ".-+".contains(c);
    if number.starts_with(|c: char| c.is_ascii_digit()) && number.chars().all(fits) {
        return Ok(number.to_owned());
    }
    let text =
        format!("{ESPFLASH} in [{TOOLS}] is {number}, but has to be a version, such as 4.7.0");
    Err(tools.problem(ESPFLASH, None, text))
}

/// As the settings of the project in this folder name it. Nothing if they are wrong, which [`read`]
/// reports.
pub fn pinned_espflash(folder: &Path) -> Option<String> {
    let open = |file: &str| fs::read_to_string(folder.join(file)).map_err(|e| e.to_string());
    let settings = File::open(SETTINGS, open).ok()?;
    let root = settings.root();
    root.has(TOOLS).then(|| espflash(&root).ok())?
}

/// Whoever writes another word expects something of it, so it is no way to turn this off.
fn check_build_scripts(root: &Section) -> Result<(), Problem> {
    match root.text(BUILD_SCRIPTS)? {
        "refuse" => Ok(()),
        other => {
            let text = format!(
                "{BUILD_SCRIPTS} is {other}, but only \"refuse\" is known. Without this line, packages may have build scripts and macros"
            );
            Err(root.problem(BUILD_SCRIPTS, None, text))
        }
    }
}

/// A board file that passed every check, without a project around it.
#[derive(Debug)]
pub struct Wiring {
    pub board: Board,
    pub target: Target,
    pub warnings: Vec<Problem>,
}

/// Checks one board file against its target. The sources also get the paths that the file names.
pub fn read_board(board_file: &str, sources: &Sources) -> Result<Wiring, Refused> {
    let (file, target) = board_and_target(board_file, sources).map_err(|p| Refused {
        problems: vec![p],
        warnings: Vec::new(),
    })?;
    let (mut problems, mut warnings) = (Vec::new(), Vec::new());
    let board = check::board(&file, sources, &target, false, &mut problems, &mut warnings);
    match board {
        Some(board) if problems.is_empty() => Ok(Wiring {
            board,
            target,
            warnings,
        }),
        _ => Err(Refused { problems, warnings }),
    }
}

fn board_and_target(board_file: &str, sources: &Sources) -> Result<(File, Target), Problem> {
    let targets = sources.targets;
    let file = File::open(board_file, sources.open)?;
    file.root().only(&["schema", "board", "buses", "devices"])?;
    let board = file.root().table("board")?;
    let id = board.text("target")?;
    let Some((id, text)) = targets.iter().find(|(known, _)| *known == id) else {
        let known: Vec<_> = targets.iter().map(|t| t.0).collect();
        let text = format!(
            "there is no target {id}. The targets are: {}",
            known.join(", ")
        );
        return Err(board.problem("target", None, text));
    };
    let target = Target::read(id, text)?;
    Ok((file, target))
}

#[cfg(test)]
mod problem_tests {
    use super::*;

    #[test]
    fn words_of_a_package_cannot_control_the_terminal() {
        let problem = Problem {
            file: "x\u{1b}".into(),
            line: None,
            code: None,
            text: "no type \u{1b}[2J\u{7}\u{202e}\nnext".into(),
        };
        let shown = problem.to_string();
        assert!(
            shown
                .chars()
                .all(|c| c == '\n' || !c.is_control() && c != '\u{202e}'),
            "{shown:?}"
        );
        assert!(shown.contains("\nnext"), "{shown:?}");
    }
}
