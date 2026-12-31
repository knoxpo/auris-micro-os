//! Which version of a tool counts here, and who decided it. proposals/toolchains.md has the reasons.
//! The first one that says something wins: the environment, this computer for the project, this
//! computer for all projects, the project, and then the release of Auris.

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use auris_board::SETTINGS;
use toml_edit::Document;

use crate::{
    output::{Failure, string},
    project, toolchain,
    toolchain::version,
};

/// What the name of every toolchain of Auris in rustup starts with.
pub const PREFIX: &str = "auris-esp32-";
const GCC: &str = "-gcc-";
pub const PIN_FILE: &str = "rust-toolchain.toml";
const COMPUTER_FILE: &str = "tools.toml";
/// In a list of where a version is chosen.
pub const ALL_PROJECTS: &str = "all projects";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// With its GCC.
    Compiler,
    Espflash,
}

pub const TOOLS: [Tool; 2] = [Tool::Compiler, Tool::Espflash];

impl Tool {
    /// In commands and files.
    pub fn id(self) -> &'static str {
        match self {
            Self::Compiler => "esp32-compiler",
            Self::Espflash => "espflash",
        }
    }

    /// For people.
    pub fn title(self) -> &'static str {
        match self {
            Self::Compiler => "ESP32 compiler",
            Self::Espflash => "espflash",
        }
    }

    fn variable(self) -> &'static str {
        match self {
            Self::Compiler => "AURIS_ESP32_COMPILER",
            Self::Espflash => "AURIS_ESPFLASH",
        }
    }

    /// Reads `tool@version`. Alone, the name of the tool is fine too.
    pub fn parse(word: &str) -> Result<(Self, Option<Wanted>), Failure> {
        let (id, wanted) = match word.split_once('@') {
            Some((id, wanted)) => (id, Some(wanted)),
            None => (word, None),
        };
        let tool = TOOLS.into_iter().find(|tool| tool.id() == id);
        let tool = tool.ok_or_else(|| {
            let known = TOOLS.map(Self::id).join(" and ");
            Failure::usage(format!("there is no tool {id}. The tools are {known}"))
        })?;
        let wanted = wanted.map(|text| Wanted::parse(tool, text)).transpose();
        let wanted = wanted.map_err(|problem| Failure::usage(format!("{word}: {problem}")))?;
        Ok((tool, wanted))
    }
}

/// What somebody asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Only the compiler has a GCC. Without one, the newest there is.
    Version {
        number: String,
        gcc: Option<String>,
    },
    Path(PathBuf),
    /// A toolchain in rustup, of any version.
    Named(String),
}

impl Wanted {
    pub fn parse(tool: Tool, text: &str) -> Result<Self, String> {
        let is_word = |text: &str| {
            let fits = |c: char| c.is_ascii_alphanumeric() || "._-+".contains(c);
            !text.is_empty() && !text.starts_with(['-', '.']) && text.chars().all(fits)
        };
        if text.contains(['/', '\\']) {
            let path = PathBuf::from(text);
            return match path.is_absolute() {
                true => Ok(Self::Path(path)),
                false => Err("a path has to start at the root of the disk".into()),
            };
        }
        let numbers = text.strip_prefix(PREFIX).unwrap_or(text);
        if tool == Tool::Compiler && (numbers.len() < text.len() || is_number(numbers)) {
            let (number, gcc) = match numbers.split_once(GCC) {
                Some((number, gcc)) => (number, Some(gcc)),
                None => (numbers, None),
            };
            if !is_word(number)
                || !is_number(number)
                || !gcc.is_none_or(|g| is_word(g) && is_number(g))
            {
                return Err(format!(
                    "{text} is no version. Write it such as {}",
                    Self::release(tool).text()
                ));
            }
            // This one was tested with one GCC.
            let own = (number == version("XTENSA_VERSION")).then(|| version("XTENSA_GCC_VERSION"));
            return Ok(Self::Version {
                number: number.into(),
                gcc: gcc.or(own).map(str::to_owned),
            });
        }
        if !is_word(text) {
            return Err(format!("{text:?} is no version, path or name"));
        }
        match tool {
            Tool::Compiler => Ok(Self::Named(text.into())),
            Tool::Espflash if is_number(text) => Ok(Self::Version {
                number: text.into(),
                gcc: None,
            }),
            Tool::Espflash => Err(format!("{text} is no version and no path")),
        }
    }

    /// What this release of Auris was tested with.
    pub fn release(tool: Tool) -> Self {
        match tool {
            Tool::Compiler => Self::Version {
                number: version("XTENSA_VERSION").into(),
                gcc: Some(version("XTENSA_GCC_VERSION").into()),
            },
            Tool::Espflash => Self::Version {
                number: version("ESPFLASH_VERSION").into(),
                gcc: None,
            },
        }
    }

    /// As in a command or a file.
    pub fn text(&self) -> String {
        match self {
            Self::Version { number, gcc } => match gcc {
                Some(gcc) => format!("{number}{GCC}{gcc}"),
                None => number.clone(),
            },
            Self::Path(path) => path.display().to_string(),
            Self::Named(name) => name.clone(),
        }
    }

    /// `version`, `path` or `name`.
    pub fn given_as(&self) -> &'static str {
        match self {
            Self::Version { .. } => "version",
            Self::Path(_) => "path",
            Self::Named(_) => "name",
        }
    }

    /// Only the version, and nothing about a path or a name, which can be private.
    pub fn number(&self) -> Option<&str> {
        match self {
            Self::Version { number, .. } => Some(number),
            _ => None,
        }
    }

    pub fn gcc(&self) -> Option<&str> {
        match self {
            Self::Version { gcc, .. } => gcc.as_deref(),
            _ => None,
        }
    }
}

fn is_number(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
}

/// Who decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Environment,
    ComputerForProject,
    Computer,
    Project,
    Release,
}

impl By {
    /// In JSON.
    pub fn id(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::ComputerForProject => "computer-for-project",
            Self::Computer => "computer",
            Self::Project => "project",
            Self::Release => "release",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        let all = [
            Self::Environment,
            Self::ComputerForProject,
            Self::Computer,
            Self::Project,
            Self::Release,
        ];
        all.into_iter().find(|by| by.id() == id)
    }

    pub fn is_override(self) -> bool {
        !matches!(self, Self::Project | Self::Release)
    }
}

/// Such as "set on this computer for all projects, by its path". Never the path or the name itself.
pub fn who(tool: Tool, by: By, given_as: &str) -> String {
    let who = match by {
        By::Environment => format!("set by {}", tool.variable()),
        By::ComputerForProject => "set on this computer for this project".into(),
        By::Computer => "set on this computer for all projects".into(),
        By::Project => "named by the project".into(),
        By::Release => "from the Auris release".into(),
    };
    match given_as {
        "path" => format!("{who}, by its path"),
        "name" => format!("{who}, by its name in rustup"),
        _ => who,
    }
}

/// Whether the files of the project name a version of the compiler.
pub fn is_pinned(folder: &Path) -> bool {
    matches!(pin(Tool::Compiler, folder), Ok(Some(_)))
}

/// What counts for one tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub tool: Tool,
    pub wanted: Wanted,
    pub by: By,
    /// What counts without an override of this computer.
    pub pinned: Wanted,
}

impl Choice {
    /// Such as "set on this computer".
    pub fn who(&self) -> String {
        who(self.tool, self.by, self.wanted.given_as())
    }

    /// What to do if it is not there.
    pub fn fix(&self) -> String {
        let id = self.tool.id();
        match (&self.wanted, self.by) {
            (Wanted::Version { .. }, _) => "Run `auris setup`, which installs it".into(),
            (_, By::Environment) => format!("Correct {}", self.tool.variable()),
            (_, By::Computer) => {
                format!("`auris tools use {id} --all --reset` ends this choice of this computer")
            }
            _ => format!("`auris tools use {id} --reset` ends this choice of this computer"),
        }
    }

    fn new(tool: Tool, folder: Option<&Path>, computer: &Computer) -> Result<Self, Failure> {
        let project = folder.map(|folder| pin(tool, folder)).transpose()?;
        let project = project.flatten();
        let (pinned, by) = match project {
            Some(wanted) => (wanted, By::Project),
            None => (Wanted::release(tool), By::Release),
        };
        let of = |scope: &Option<Tools>| scope.as_ref().and_then(|tools| tools.get(tool).cloned());
        let for_project = folder.and_then(|folder| of(&computer.project(folder)));
        let choice = |wanted, by| Self {
            tool,
            wanted,
            by,
            pinned: pinned.clone(),
        };
        if let Some(text) = env::var_os(tool.variable()).filter(|text| !text.is_empty()) {
            let wanted = Wanted::parse(tool, &text.to_string_lossy());
            let wanted = wanted
                .map_err(|problem| Failure::usage(format!("{}: {problem}", tool.variable())))?;
            return Ok(choice(wanted, By::Environment));
        }
        Ok(if let Some(wanted) = for_project {
            choice(wanted, By::ComputerForProject)
        } else if let Some(wanted) = of(&Some(computer.all.clone())) {
            choice(wanted, By::Computer)
        } else {
            choice(pinned.clone(), by)
        })
    }
}

/// What counts in the current folder. The files are read once.
pub fn here(tool: Tool) -> Result<&'static Choice, Failure> {
    static CHOICES: OnceLock<Result<[Choice; 2], Failure>> = OnceLock::new();
    let choices = CHOICES.get_or_init(|| {
        let here = project::here()?;
        let folder = project::folder(&here);
        let computer = Computer::read()?;
        let choice = |tool| Choice::new(tool, folder, &computer);
        Ok([choice(Tool::Compiler)?, choice(Tool::Espflash)?])
    });
    let choices = choices.as_ref().map_err(Failure::clone)?;
    Ok(&choices[tool as usize])
}

/// What the files of the project say. `esp` is from before the names had versions, and leaves it to
/// the release, as every other name does that Auris did not make.
fn pin(tool: Tool, folder: &Path) -> Result<Option<Wanted>, Failure> {
    if tool == Tool::Espflash {
        // Whatever is wrong in this file, everything else that reads it says so.
        let number = auris_board::pinned_espflash(folder);
        return Ok(number.map(|number| Wanted::Version { number, gcc: None }));
    }
    let file = folder.join(PIN_FILE);
    let text = fs::read_to_string(&file).unwrap_or_default();
    let wrong =
        |problem: &str| Failure::failed(format!("cannot use {}: {problem}", file.display()));
    let document = Document::parse(text).map_err(|e| wrong(e.message()))?;
    let channel = document
        .get("toolchain")
        .and_then(|t| t.get("channel")?.as_str());
    let Some(channel) = channel.filter(|name| name.starts_with(PREFIX)) else {
        return Ok(None);
    };
    let wanted = Wanted::parse(tool, channel).map_err(|problem| wrong(&problem))?;
    Ok(Some(wanted))
}

/// One choice for each tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tools([Option<Wanted>; 2]);

impl Tools {
    pub fn get(&self, tool: Tool) -> Option<&Wanted> {
        self.0[tool as usize].as_ref()
    }

    pub fn set(&mut self, tool: Tool, wanted: Option<Wanted>) {
        self.0[tool as usize] = wanted;
    }

    fn lines(&self) -> String {
        let lines = TOOLS.into_iter().filter_map(|tool| {
            let wanted = self.get(tool)?.text();
            Some(format!("{} = {}\n", tool.id(), string(&wanted)))
        });
        lines.collect()
    }
}

/// The choices of this computer, in `~/.auris/tools.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Computer {
    pub all: Tools,
    pub projects: Vec<(String, Tools)>,
    /// The overrides of rustup that `auris tools use` has set itself: the folder and the name.
    overrides: Vec<(String, String)>,
}

/// The same for each way to write the path of a folder.
pub fn real(folder: &Path) -> PathBuf {
    folder.canonicalize().unwrap_or_else(|_| folder.to_owned())
}

impl Computer {
    fn file() -> Result<PathBuf, Failure> {
        Ok(toolchain::auris_home()?.join(COMPUTER_FILE))
    }

    pub fn read() -> Result<Self, Failure> {
        let file = Self::file()?;
        let wrong =
            |problem: String| Failure::failed(format!("cannot use {}: {problem}", file.display()));
        match fs::read_to_string(&file) {
            Ok(text) => Self::parse(text).map_err(wrong),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(wrong(e.to_string())),
        }
    }

    /// Refuses what it does not know, or a choice with a typing mistake would not count, unseen.
    fn parse(text: String) -> Result<Self, String> {
        let document = Document::parse(text).map_err(|e| e.message().replace('\n', ", "))?;
        if document.get("schema").and_then(|s| s.as_integer()) != Some(1) {
            return Err("it needs the line `schema = 1` at the top".into());
        }
        let tools = |place: &str, item: &toml_edit::Item| {
            let table = item
                .as_table_like()
                .ok_or(format!("{place} has to be a table"))?;
            let mut tools = Tools::default();
            for (id, value) in table.iter() {
                let tool = TOOLS.into_iter().find(|tool| tool.id() == id);
                let tool = tool.ok_or(format!("there is no tool {id}, in {place}"))?;
                let text = value
                    .as_str()
                    .ok_or(format!("{id} in {place} has to be text in quotes"))?;
                let wanted =
                    Wanted::parse(tool, text).map_err(|e| format!("{id} in {place}: {e}"))?;
                tools.set(tool, Some(wanted));
            }
            Ok::<_, String>(tools)
        };
        let mut computer = Self::default();
        for (key, item) in document.iter() {
            match key {
                "schema" => {}
                "all" => computer.all = tools("[all]", item)?,
                "projects" => {
                    let table = item.as_table_like().ok_or("projects has to be a table")?;
                    for (folder, item) in table.iter() {
                        let place = format!("[projects.{folder:?}]");
                        computer
                            .projects
                            .push((folder.into(), tools(&place, item)?));
                    }
                }
                "rustup-overrides" => {
                    let table = item
                        .as_table_like()
                        .ok_or("rustup-overrides has to be a table")?;
                    for (folder, name) in table.iter() {
                        let name = name
                            .as_str()
                            .ok_or("a rustup override has to be text in quotes")?;
                        computer.overrides.push((folder.into(), name.into()));
                    }
                }
                _ => {
                    return Err(format!(
                        "{key} is unknown. It can have [all], [projects] and [rustup-overrides]"
                    ));
                }
            }
        }
        Ok(computer)
    }

    pub fn project(&self, folder: &Path) -> Option<Tools> {
        let folder = real(folder);
        let found = self
            .projects
            .iter()
            .find(|(path, _)| real(Path::new(path)) == folder);
        found.map(|(_, tools)| tools.clone())
    }

    /// The choices for this project, or for all, to change them.
    pub fn scope(&mut self, folder: Option<&Path>) -> &mut Tools {
        let Some(folder) = folder.map(real) else {
            return &mut self.all;
        };
        let projects = &mut self.projects;
        let at = projects
            .iter()
            .position(|(path, _)| real(Path::new(path)) == folder);
        let at = at.unwrap_or_else(|| {
            projects.push((folder.display().to_string(), Tools::default()));
            projects.len() - 1
        });
        &mut projects[at].1
    }

    /// The override of rustup for this folder that Auris set.
    pub fn override_set(&self, folder: &Path) -> Option<&str> {
        let folder = real(folder);
        let found = self
            .overrides
            .iter()
            .find(|(path, _)| real(Path::new(path)) == folder);
        found.map(|(_, name)| name.as_str())
    }

    pub fn note_override(&mut self, folder: &Path, name: Option<String>) {
        let folder = real(folder);
        self.overrides
            .retain(|(path, _)| real(Path::new(path)) != folder);
        if let Some(name) = name {
            self.overrides.push((folder.display().to_string(), name));
        }
    }

    fn text(&self) -> String {
        let mut text = String::from(
            "# What this computer uses in place of what a project names. `auris tools use` writes this\n# file again each time, without comments of your own.\nschema = 1\n",
        );
        let projects = self.projects.iter();
        let projects = projects.map(|(path, tools)| (format!("projects.{}", string(path)), tools));
        for (name, tools) in [("all".to_owned(), &self.all)].into_iter().chain(projects) {
            if *tools != Tools::default() {
                text += &format!("\n[{name}]\n{}", tools.lines());
            }
        }
        if !self.overrides.is_empty() {
            text += "\n# The overrides that Auris has set in rustup.\n[rustup-overrides]\n";
            for (folder, name) in &self.overrides {
                text += &format!("{} = {}\n", string(folder), string(name));
            }
        }
        text
    }

    /// Nobody ever reads half of it.
    pub fn write(&self) -> Result<(), Failure> {
        let file = Self::file()?;
        let new = file.with_extension("new");
        let write = || {
            fs::create_dir_all(file.parent().expect("it is in a folder"))?;
            fs::write(&new, self.text())?;
            fs::rename(&new, &file)
        };
        write().map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))
    }

    /// Where this computer names this version of the tool.
    pub fn uses(&self, tool: Tool, number: &str, gcc: Option<&str>) -> Vec<String> {
        let fits = |tools: &Tools| {
            tools.get(tool).is_some_and(|wanted| {
                wanted.number() == Some(number)
                    && (wanted.gcc().is_none() || gcc.is_none() || wanted.gcc() == gcc)
            })
        };
        let all = fits(&self.all).then(|| ALL_PROJECTS.to_owned());
        let projects = self.projects.iter().filter(|(_, tools)| fits(tools));
        all.into_iter()
            .chain(projects.map(|(path, _)| path.clone()))
            .collect()
    }
}

/// Where the pin of a project is, for messages.
pub fn pin_file(tool: Tool) -> &'static str {
    match tool {
        Tool::Compiler => PIN_FILE,
        Tool::Espflash => SETTINGS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(number: &str, gcc: Option<&str>) -> Wanted {
        Wanted::Version {
            number: number.into(),
            gcc: gcc.map(str::to_owned),
        }
    }

    /// A path from the root of the disk, as this system writes one.
    const FROM_ROOT: &str = if cfg!(windows) { "C:/x/y z" } else { "/x/y z" };

    #[test]
    fn a_choice_is_a_version_a_path_or_a_name() {
        let compiler = |text: &str| Wanted::parse(Tool::Compiler, text);
        let own = versions("1.100.0.0", Some("16.1.0_20260609"));
        for text in [
            "1.100.0.0",
            "1.100.0.0-gcc-16.1.0_20260609",
            "auris-esp32-1.100.0.0-gcc-16.1.0_20260609",
        ] {
            assert_eq!(compiler(text), Ok(own.clone()));
        }
        assert_eq!(own, Wanted::release(Tool::Compiler));
        assert_eq!(compiler(&own.text()), Ok(own));
        assert_eq!(compiler("1.99.0.0"), Ok(versions("1.99.0.0", None)));
        assert_eq!(compiler("esp"), Ok(Wanted::Named("esp".into())));
        assert_eq!(compiler(FROM_ROOT), Ok(Wanted::Path(FROM_ROOT.into())));
        let espflash = |text: &str| Wanted::parse(Tool::Espflash, text);
        assert_eq!(espflash("4.8.0"), Ok(versions("4.8.0", None)));
        for wrong in [
            "",
            "a b",
            "x/y",
            "auris-esp32-",
            "auris-esp32-1.0-gcc-",
            "-x",
            "1.0;x",
        ] {
            assert!(compiler(wrong).is_err(), "{wrong}");
        }
        for wrong in ["esp", "", "4/8"] {
            assert!(espflash(wrong).is_err(), "{wrong}");
        }
        assert!(Tool::parse("python@3").is_err());
        assert_eq!(Tool::parse("espflash").unwrap(), (Tool::Espflash, None));
    }

    #[test]
    fn the_file_of_the_computer_keeps_its_choices() {
        let mut computer = Computer::default();
        let esp = Some(Wanted::Named("esp".into()));
        computer.all.set(Tool::Compiler, esp.clone());
        let project = Path::new("/no such/\"lamp\"");
        let tools = computer.scope(Some(project));
        tools.set(Tool::Compiler, Some(versions("1.99.0.0", None)));
        tools.set(Tool::Espflash, Some(Wanted::Path(FROM_ROOT.into())));
        computer.note_override(project, Some("auris-esp32-1.99.0.0-gcc-15".into()));
        let again = Computer::parse(computer.text()).unwrap();
        assert_eq!(again, computer);
        assert_eq!(
            again.project(project).as_ref(),
            Some(&computer.projects[0].1)
        );
        assert_eq!(again.project(Path::new("/other")), None);
        assert_eq!(
            computer.uses(Tool::Compiler, "1.99.0.0", Some("15")).len(),
            1
        );
        assert!(computer.uses(Tool::Compiler, "1.98.0.0", None).is_empty());
        for (text, problem) in [
            ("", "schema = 1"),
            ("schema = 2", "schema = 1"),
            ("schema = 1\n[al]\n", "al is unknown"),
            (
                "schema = 1\n[all]\nesp32 = \"esp\"",
                "there is no tool esp32, in [all]",
            ),
            ("schema = 1\n[all]\nespflash = 4", "has to be text"),
            (
                "schema = 1\n[projects.\"/a\"]\nespflash = \"x\"",
                "[projects.\"/a\"]",
            ),
        ] {
            let error = Computer::parse(text.into()).unwrap_err();
            assert!(error.contains(problem), "{error}");
        }
    }
}
