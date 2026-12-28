//! The metadata that a package declares in `[package.metadata.auris]` of its Cargo.toml, and the
//! checks that Cargo cannot do. The format is described in docs/packages.md.

use std::fmt;

use crate::{
    PROFILES, Problem, Profile, TARGETS, Target,
    toml::{File, Section},
};

const KINDS: &[&str] = &["driver", "service", "library", "board"];
/// Their names are known, so that the message can say that they do not work yet.
const PLANNED: &[&str] = &["protocol", "template", "tool"];
const PARTS: &[(&str, Part)] = &[
    ("input", Part::Input),
    ("output", Part::Output),
    ("analog", Part::Analog),
    ("i2c", Part::I2c),
];

#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub kind: Kind,
    /// IDs. Empty if it works on every one.
    pub targets: Vec<String>,
    /// IDs. Empty if it works with every one.
    pub profiles: Vec<String>,
    pub provides: Vec<Interface>,
    pub uses: Vec<Interface>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Driver {
        /// What it is connected to, by the names that a board file uses in `bind`.
        bind: Vec<(String, Part)>,
        /// The most that its own functions take, without the pin or bus below them.
        stack_bytes: u32,
        /// For data that it sends or receives.
        buffer_bytes: u32,
        heap: bool,
    },
    Service,
    Library,
    Board,
}

/// What a driver can be connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Input,
    Output,
    Analog,
    I2c,
}

/// Such as `motor.telemetry.v1`. Two versions of one interface do not fit together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    pub name: String,
    pub version: u32,
}

impl fmt::Display for Interface {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.v{}", self.name, self.version)
    }
}

impl Interface {
    fn read(text: &str) -> Option<Self> {
        let (name, version) = text.rsplit_once(".v")?;
        let word = |word: &str| {
            word.starts_with(|c: char| c.is_ascii_lowercase())
                && word
                    .chars()
                    .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
        };
        // Only one way to write it, so no `v01` and no `v+1`.
        let number = version.parse().ok().filter(|&n: &u32| n > 0)?;
        (name.split('.').all(word) && version == number.to_string()).then(|| Self {
            name: name.into(),
            version: number,
        })
    }
}

impl Package {
    /// `file` is only for the messages, and `text` the Cargo.toml.
    pub fn read(file: &str, text: String) -> Result<Self, Problem> {
        let file = File::parse_any(file, text)?;
        Self::from(&section(&file)?, &file)
    }

    fn from(section: &Section, file: &File) -> Result<Self, Problem> {
        section.schema()?;
        let kind = section.text("kind")?;
        let mut known = vec!["schema", "kind", "targets", "profiles"];
        known.extend(match kind {
            "driver" => &[
                "provides",
                "uses",
                "bind",
                "stack_bytes",
                "buffer_bytes",
                "heap",
            ][..],
            "service" | "library" => &["provides", "uses"],
            "board" => &[],
            _ => {
                let text = if PLANNED.contains(&kind) {
                    format!("the kind {kind} is planned and does not work yet")
                } else {
                    format!("there is no kind {kind}")
                };
                let text = format!("{text}. The kinds are: {}", KINDS.join(", "));
                return Err(section.problem("kind", None, text));
            }
        });
        section.only(&known)?;

        let targets: Vec<_> = TARGETS.iter().map(|(id, _)| *id).collect();
        let profiles: Vec<_> = PROFILES.iter().map(|p| p.id).collect();
        let targets = ids(section, "targets", "target", &targets)?;
        let profiles = ids(section, "profiles", "profile", &profiles)?;
        if kind == "board" && targets.len() != 1 {
            let text =
                "a board is built around one target, so targets has to name exactly that one"
                    .to_owned();
            return Err(section.problem("targets", None, text));
        }
        Ok(Self {
            name: file.root().table("package")?.text("name")?.into(),
            kind: match kind {
                "driver" => driver(section)?,
                "service" => Kind::Service,
                "library" => Kind::Library,
                _ => Kind::Board,
            },
            targets,
            profiles,
            provides: interfaces(section, "provides")?,
            uses: interfaces(section, "uses")?,
        })
    }
}

fn section(file: &File) -> Result<Section<'_>, Problem> {
    let package = file.root().table("package")?;
    package.table("metadata")?.table("auris")
}

fn driver(section: &Section) -> Result<Kind, Problem> {
    let table = section.table("bind")?;
    let bind = table.keys().map(|key| {
        let word = table.text(key)?;
        match PARTS.iter().find(|(known, _)| *known == word) {
            Some((_, part)) => Ok((key.to_owned(), *part)),
            None => {
                let known: Vec<_> = PARTS.iter().map(|p| p.0).collect();
                let text = format!(
                    "{key} cannot be bound to {word}. A driver can be bound to: {}",
                    known.join(", ")
                );
                Err(table.problem(key, None, text))
            }
        }
    });
    let bind = bind.collect::<Result<Vec<_>, _>>()?;
    if bind.is_empty() {
        let text = "bind is empty. Say what the driver is connected to, such as { bus = \"i2c\" }. A package that needs no pin and no bus is a library";
        return Err(section.problem("bind", None, text.into()));
    }
    Ok(Kind::Driver {
        bind,
        stack_bytes: section.number("stack_bytes", 0..=u32::MAX)?,
        buffer_bytes: section.number("buffer_bytes", 0..=u32::MAX)?,
        heap: section.flag("heap")?,
    })
}

fn ids(section: &Section, key: &str, what: &str, known: &[&str]) -> Result<Vec<String>, Problem> {
    if !section.has(key) {
        return Ok(Vec::new());
    }
    let list = section.texts(key)?;
    if let Some(id) = list.iter().find(|id| !known.contains(id)) {
        let text = format!(
            "there is no {what} {id}. The {what}s are: {}",
            known.join(", ")
        );
        return Err(section.problem(key, None, text));
    }
    Ok(list.into_iter().map(str::to_owned).collect())
}

fn interfaces(section: &Section, key: &str) -> Result<Vec<Interface>, Problem> {
    if !section.has(key) {
        return Ok(Vec::new());
    }
    let list = section.texts(key)?.into_iter().map(|text| {
        Interface::read(text).ok_or_else(|| {
            let text = format!(
                "{text} is no interface. Write words in small letters and a version, such as motor.telemetry.v1"
            );
            section.problem(key, None, text)
        })
    });
    list.collect()
}

/// Checks the packages of a program against its target, its profile and each other. `manifests` are
/// the paths of their Cargo.toml files, which all have Auris metadata. Reports one problem at most
/// for each package.
pub fn check_packages(
    manifests: &[&str],
    open: impl Fn(&str) -> Result<String, String>,
    target: &Target,
    profile: &Profile,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut packages = Vec::new();
    for name in manifests {
        let read = File::open_any(name, &open).and_then(|file| {
            let package = Package::from(&section(&file)?, &file)?;
            Ok((file, package))
        });
        match read {
            Ok(read) => packages.push(read),
            Err(problem) => problems.push(problem),
        }
    }
    for (file, package) in &packages {
        let others = packages.iter().map(|(_, package)| package);
        let found = section(file).and_then(|s| fits(package, &s, target, profile, others));
        problems.extend(found.err());
    }
    problems
}

fn fits<'a>(
    package: &Package,
    section: &Section,
    target: &Target,
    profile: &Profile,
    all: impl Iterator<Item = &'a Package> + Clone,
) -> Result<(), Problem> {
    let name = &package.name;
    for (key, list, has) in [
        ("targets", &package.targets, target.id.as_str()),
        ("profiles", &package.profiles, profile.id),
    ] {
        if !list.is_empty() && !list.iter().any(|id| id == has) {
            let what = key.trim_end_matches('s');
            let text = format!(
                "the package {name} does not support the {what} {has} of this project, only: {}",
                list.join(", ")
            );
            return Err(section.problem(key, Some("HW-008"), text));
        }
    }
    if let Kind::Driver { bind, .. } = &package.kind {
        let missing = bind.iter().find_map(|(key, part)| match part {
            Part::I2c if !target.buses.iter().any(|b| b.kind == "i2c") => Some((key, "I2C bus")),
            Part::Analog if target.pins.adc1.is_empty() => Some((key, "analog input")),
            _ => None,
        });
        if let Some((key, what)) = missing {
            let text = format!(
                "the package {name} needs an {what}, but the target {} has none",
                target.id
            );
            return Err(section.table("bind")?.problem(key, Some("HW-008"), text));
        }
    }
    for wanted in &package.uses {
        let same = |p: &'a Package| {
            let found = p.provides.iter().filter(|i| i.name == wanted.name);
            found.map(move |i| (i, p))
        };
        let mut found = all.clone().flat_map(same).peekable();
        let Some(&(other, by)) = found.peek() else {
            continue;
        };
        if !found.any(|(i, _)| i == wanted) {
            let text = format!(
                "the package {name} uses {wanted}, but {} provides {other}. Use versions of both that have the same interface",
                by.name
            );
            return Err(section.problem("uses", None, text));
        }
    }
    Ok(())
}
