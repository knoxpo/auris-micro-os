//! Reads the settings of a project, its board file and the target file, refuses wrong ones, and
//! makes the board module. `auris build` and the `auris::board!` macro both use this, so they
//! cannot disagree. The format is described in docs/board-files.md. The metadata of a package is in
//! docs/packages.md, and only `auris build` checks it.

mod check;
mod drivers;
mod module;
mod package;
mod power;
mod profile;
mod rules;
mod target;
mod toml;

use std::{cell::RefCell, fmt, fs, path::Path};

pub use check::{Actuator, Board, Device};
pub use package::{Binding, Interface, Kind, Package, Part, check_c_code, check_packages};
pub use power::Power;
pub use profile::{FlashSize, PROFILES, Profile, profile};
pub use rules::{RULES, Rule};
pub use target::{Target, flash_kib};
use toml::{File, Section};

pub const SETTINGS: &str = "auris.toml";
/// The setting that lets no package run code on this computer.
pub const BUILD_SCRIPTS: &str = "build_scripts";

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

/// A planned service is still a known name, so we can explain why it does not work.
const SERVICES: &[&str] = &[
    "ble",
    "update",
    "storage",
    "diagnostics",
    "power",
    "actuators",
];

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

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:", self.file)?;
        if let Some(line) = self.line {
            write!(f, "{line}:")?;
        }
        if let Some(code) = self.code {
            write!(f, " {code}:")?;
        }
        write!(f, " {}", self.text)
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
    pub warnings: Vec<Problem>,
}

impl Project {
    /// The profile for people, such as `micro` or `lite with 1MB of flash`.
    pub fn profile_name(&self) -> String {
        self.profile.with_size(self.flash_size)
    }

    /// The board module as Rust code.
    pub fn module(&self) -> String {
        module::code(&self.board, &self.board_file)
    }
}

/// Reads and checks the project in this folder.
pub fn read(folder: &Path) -> Result<Project, Refused> {
    let open = |file: &str| fs::read_to_string(folder.join(file)).map_err(|e| e.to_string());
    read_with(open, TARGETS)
}

/// As [`read`], with another source of files and other targets.
pub fn read_with(
    open: impl Fn(&str) -> Result<String, String>,
    targets: &[(&str, &str)],
) -> Result<Project, Refused> {
    let files = RefCell::new(Vec::new());
    let open = |file: &str| {
        files.borrow_mut().push(file.to_owned());
        open(file)
    };
    let one = |problem| Refused {
        problems: vec![problem],
        warnings: Vec::new(),
    };
    let settings = File::open(SETTINGS, open).map_err(one)?;
    let root = settings.root();
    root.only(&["schema", BUILD_SCRIPTS, "app", "services"])
        .map_err(one)?;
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
    let mut power = None;
    let (mut background, mut runtime) = (true, false);
    if root.has("services") {
        let services = root.table("services").map_err(one)?;
        services.only(SERVICES).map_err(one)?;
        if services.has("power") {
            let section = services.table("power").map_err(one)?;
            match Power::read(&section) {
                Ok(found) => power = Some((section, found)),
                Err(problem) => problems.push(problem),
            }
        }
        if services.has("actuators") {
            let section = services.table("actuators").map_err(one)?;
            section.only(&["mode", "runtime"]).map_err(one)?;
            if section.has("mode") {
                background = match section.text("mode").map_err(one)? {
                    "background" => true,
                    "manual" => false,
                    _ => {
                        return Err(one(section.problem(
                            "mode",
                            None,
                            "actuator mode must be background or manual".into(),
                        )));
                    }
                };
            }
            if section.has("runtime") {
                runtime = section.flag("runtime").map_err(one)?;
            }
        }
        problems.extend(
            services
                .keys()
                .filter(|name| !matches!(*name, "power" | "actuators"))
                .map(|name| {
                    let text =
                        format!("the service {name} is planned and does not work yet. Remove it");
                    services.problem(name, None, text)
                }),
        );
    }

    let board_file = app.text("board").map_err(one)?;
    let (file, target) = board_and_target(board_file, &open, targets).map_err(one)?;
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

    let mut warnings = Vec::new();
    let mut board = check::board(&file, &open, &target, &mut problems, &mut warnings);
    if let Some(board) = &mut board {
        board.background &= background;
        for actuator in board.devices.iter_mut().filter_map(|d| d.actuator.as_mut()) {
            if board.background {
                actuator.features.push("background");
            }
            if runtime {
                actuator.features.push("runtime");
            }
        }
    }
    // A device that was refused is not in the board, and would look like a missing one.
    if let (Some(board), Some((section, power)), true) = (&mut board, power, problems.is_empty()) {
        problems.extend(power.check(&section, board, &mut warnings).err());
        board.power = Some(power);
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
            warnings,
        }),
        _ => Err(Refused { problems, warnings }),
    }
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

/// Checks one board file against its target. `open` also gets the paths that the file names.
pub fn read_board(
    board_file: &str,
    open: impl Fn(&str) -> Result<String, String>,
) -> Result<Wiring, Refused> {
    let (file, target) = board_and_target(board_file, &open, TARGETS).map_err(|p| Refused {
        problems: vec![p],
        warnings: Vec::new(),
    })?;
    let (mut problems, mut warnings) = (Vec::new(), Vec::new());
    let board = check::board(&file, &open, &target, &mut problems, &mut warnings);
    match board {
        Some(board) if problems.is_empty() => Ok(Wiring {
            board,
            target,
            warnings,
        }),
        _ => Err(Refused { problems, warnings }),
    }
}

fn board_and_target(
    board_file: &str,
    open: &dyn Fn(&str) -> Result<String, String>,
    targets: &[(&str, &str)],
) -> Result<(File, Target), Problem> {
    let file = File::open(board_file, open)?;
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
