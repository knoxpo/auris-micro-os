//! The metadata that a package declares in `[package.metadata.auris]` of its Cargo.toml, and the
//! checks that Cargo cannot do. The format is described in docs/packages.md.

use std::fmt;

use crate::{
    PROFILES, Problem, Profile, TARGETS, Target,
    drivers::{UART, is_planned},
    toml::{File, Section},
};

const KINDS: &[&str] = &["driver", "service", "library", "board"];
/// Their names are known, so that the message can say that they do not work yet.
const PLANNED: &[&str] = &["protocol", "template", "tool"];
const PARTS: &[(&str, Part)] = &[
    ("gpio-input", Part::Input),
    ("gpio-output", Part::Output),
    ("analog-input", Part::Analog),
    ("i2c", Part::I2c),
    ("uart", Part::Uart),
    ("one-wire", Part::OneWire),
];
/// The version of the rules between Auris and a driver.
const ADI: u32 = 1;

#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub kind: Kind,
    /// It says that it contains C code.
    pub c_code: bool,
    /// Such as esp32. Empty if it works on every one.
    pub chips: Vec<String>,
    /// IDs. Empty if it works with every one.
    pub profiles: Vec<String>,
    pub provides: Vec<Interface>,
    pub uses: Vec<Interface>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Driver {
        bind: Vec<Binding>,
        /// The most that its own functions take, without the pin or bus below them.
        stack_bytes: u32,
        /// For data that it sends or receives.
        buffer_bytes: u32,
        heap: bool,
    },
    Service,
    Library,
    Board {
        /// Its ID.
        target: String,
    },
}

/// Something that a driver is connected to.
#[derive(Debug, PartialEq, Eq)]
pub struct Binding {
    /// As in `bind` of a board file.
    pub name: String,
    pub part: Part,
    /// A bus that no other device may use.
    pub exclusive: bool,
    /// An input that has to wake the driver.
    pub interrupt: bool,
    /// The driver also works without it.
    pub optional: bool,
}

/// What a driver can be connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Input,
    Output,
    Analog,
    I2c,
    Uart,
    OneWire,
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
        let mut known = vec!["schema", "kind", "profiles"];
        known.extend(match kind {
            "driver" => &[
                "adi",
                "c_code",
                "chips",
                "provides",
                "uses",
                "bind",
                "stack_bytes",
                "buffer_bytes",
                "heap",
            ][..],
            "service" | "library" => &["c_code", "chips", "provides", "uses"],
            "board" => &["target"],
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

        Ok(Self {
            name: file.root().table("package")?.text("name")?.into(),
            kind: match kind {
                "driver" => driver(section)?,
                "service" => Kind::Service,
                "library" => Kind::Library,
                _ => board(section)?,
            },
            c_code: section.has("c_code") && section.flag("c_code")?,
            // Any name, because a package can work on a chip that this Auris does not know.
            chips: texts(section, "chips")?,
            profiles: profiles(section)?,
            provides: interfaces(section, "provides")?,
            uses: interfaces(section, "uses")?,
        })
    }
}

fn section(file: &File) -> Result<Section<'_>, Problem> {
    let package = file.root().table("package")?;
    package.table("metadata")?.table("auris")
}

fn board(section: &Section) -> Result<Kind, Problem> {
    let target = section.text("target")?;
    let known: Vec<_> = TARGETS.iter().map(|(id, _)| *id).collect();
    known_id(section, "target", target, &known)?;
    Ok(Kind::Board {
        target: target.into(),
    })
}

fn driver(section: &Section) -> Result<Kind, Problem> {
    let adi = section.number("adi", 1..=u32::MAX)?;
    if adi != ADI {
        let text = format!(
            "the driver was made for version {adi} of the driver interface, but this version of Auris has {ADI}. Use a version of the package that was made for this one"
        );
        return Err(section.problem("adi", None, text));
    }
    let table = section.table("bind")?;
    let bind = table.keys().map(|name| binding(name, &table.table(name)?));
    let bind = bind.collect::<Result<Vec<_>, _>>()?;
    if bind.is_empty() {
        let text = "bind is empty. Say what the driver is connected to, such as bus.type = \"i2c\". A package that needs no pin and no bus is a library";
        return Err(section.problem("bind", None, text.into()));
    }
    Ok(Kind::Driver {
        bind,
        stack_bytes: section.number("stack_bytes", 0..=u32::MAX)?,
        buffer_bytes: if section.has("buffer_bytes") {
            section.number("buffer_bytes", 0..=u32::MAX)?
        } else {
            0
        },
        heap: section.flag("heap")?,
    })
}

fn binding(name: &str, section: &Section) -> Result<Binding, Problem> {
    let word = section.text("type")?;
    let Some((_, part)) = PARTS.iter().find(|(known, _)| *known == word) else {
        let known: Vec<_> = PARTS.iter().map(|p| p.0).collect();
        let text = format!(
            "there is no type {word} for a binding. The types are: {}",
            known.join(", ")
        );
        return Err(section.problem("type", None, text));
    };
    section.only(match part {
        Part::Input => &["type", "optional", "interrupt"],
        Part::I2c | Part::Uart | Part::OneWire => &["type", "optional", "exclusive"],
        Part::Output | Part::Analog => &["type", "optional"],
    })?;
    let flag = |key| Ok(section.has(key) && section.flag(key)?);
    Ok(Binding {
        name: name.into(),
        part: *part,
        exclusive: flag("exclusive")?,
        interrupt: flag("interrupt")?,
        optional: flag("optional")?,
    })
}

/// Empty if the setting is not there.
fn texts(section: &Section, key: &str) -> Result<Vec<String>, Problem> {
    if !section.has(key) {
        return Ok(Vec::new());
    }
    let list = section.texts(key)?.into_iter();
    Ok(list.map(str::to_owned).collect())
}

fn profiles(section: &Section) -> Result<Vec<String>, Problem> {
    let known: Vec<_> = PROFILES.iter().map(|p| p.id).collect();
    let list = texts(section, "profiles")?;
    for id in &list {
        known_id(section, "profiles", id, &known)?;
    }
    Ok(list)
}

fn known_id(section: &Section, key: &str, id: &str, known: &[&str]) -> Result<(), Problem> {
    if known.contains(&id) {
        return Ok(());
    }
    let what = key.trim_end_matches('s');
    let known = known.join(", ");
    let text = format!("there is no {what} {id}. The {what}s are: {known}");
    Err(section.problem(key, None, text))
}

fn interfaces(section: &Section, key: &str) -> Result<Vec<Interface>, Problem> {
    let list = texts(section, key)?.into_iter().map(|text| {
        Interface::read(&text).ok_or_else(|| {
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

/// The problem of a package whose build has linked C code or a finished library, if its metadata does
/// not say so.
pub fn check_c_code(manifest: &str, text: String) -> Option<Problem> {
    let found = || {
        let file = File::parse_any(manifest, text)?;
        let section = section(&file)?;
        let package = Package::from(&section, &file)?;
        if package.c_code {
            return Ok(());
        }
        if let Kind::Board { .. } = package.kind {
            let text = format!(
                "the package {} contains C code or a finished library, which a board cannot have. Move it to a package of the kind driver or library",
                package.name
            );
            return Err(section.problem("kind", None, text));
        }
        let text = format!(
            "the package {} contains C code or a finished library, but does not say so. Write c_code = true",
            package.name
        );
        Err(section.problem("c_code", None, text))
    };
    found().err()
}

fn fits<'a>(
    package: &Package,
    section: &Section,
    target: &Target,
    profile: &Profile,
    all: impl Iterator<Item = &'a Package> + Clone,
) -> Result<(), Problem> {
    let name = &package.name;
    let board = match &package.kind {
        Kind::Board { target } => std::slice::from_ref(target),
        _ => &[],
    };
    for (key, list, has) in [
        ("target", board, target.id.as_str()),
        ("chips", &package.chips, &target.chip),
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
        let has_bus = |kind| target.buses.iter().any(|b| b.kind == kind);
        let missing = bind.iter().filter(|b| !b.optional).find_map(|b| {
            let (there, what) = match b.part {
                Part::I2c => (has_bus("i2c"), "an I2C bus"),
                Part::Uart => (has_bus("uart"), "a UART"),
                Part::OneWire => (has_bus("one-wire"), "a 1-Wire bus"),
                Part::Analog => (!target.pins.adc1.is_empty(), "an analog input"),
                Part::Input | Part::Output => return None,
            };
            (!there).then_some((&b.name, what))
        });
        let uart = bind.iter().find(|b| b.part == Part::Uart && !b.optional);
        let planned = uart.filter(|_| is_planned(UART));
        let missing = missing.or(planned.map(|b| (&b.name, "")));
        if let Some((key, what)) = missing {
            let text = match what {
                "" => format!(
                    "the package {name} needs a UART, which is planned and does not work yet"
                ),
                _ => format!(
                    "the package {name} needs {what}, but the target {} has none",
                    target.id
                ),
            };
            let binding = section.table("bind")?.table(key)?;
            return Err(binding.problem("type", Some("HW-008"), text));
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
