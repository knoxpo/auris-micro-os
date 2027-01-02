//! The metadata that a package declares in `[package.metadata.auris]` of its Cargo.toml, and the
//! checks that Cargo cannot do. The format is described in docs/packages.md.

use std::fmt;

use crate::{
    KEYWORDS, PROFILES, Problem, Profile, TARGETS, Target,
    drivers::{ACTIVE_LOW, ADDRESS, FREQUENCY, PULL},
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
/// The versions of the rules between Auris and a driver. A board file can name a driver of the second.
const ADI: [u32; 2] = [1, 2];
/// Of version 2: what `embedded-hal` has a trait for.
const PARTS_2: &[(&str, Part)] = &[
    ("gpio-input", Part::Input),
    ("gpio-output", Part::Output),
    ("pwm", Part::Pwm),
    ("i2c", Part::I2c),
    ("bit-output", Part::Bits),
];
const PLANNED_PARTS_2: &[&str] = &["spi"];
const OPTIONS: &[&str] = &["flag", "choice", "number", "size"];
/// Settings of a device that Auris reads itself, so no option of a driver can have their names.
const TAKEN: &[&str] = &[
    "driver", "class", "bind", ADDRESS, PULL, ACTIVE_LOW, FREQUENCY,
];
/// Of a package of version 2, beside the name of its type and of its choices.
const TYPES: &[&str] = &["Self", "Bind", "Options"];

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
        /// What a board file needs to name it. `None` in version 1 of the driver interface.
        module: Option<Module>,
    },
    Service,
    Library,
    Board {
        /// Its ID.
        target: String,
    },
}

/// How the board module makes a driver, and what the board file can choose.
#[derive(Debug, PartialEq, Eq)]
pub struct Module {
    /// The name of its Rust type.
    pub device: String,
    /// In the order of the file, which is that of the sizes in its type.
    pub options: Vec<(String, Choice)>,
}

/// What an option can be. Without a default, it has to be in the board file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Flag {
        default: bool,
    },
    OneOf {
        values: Vec<String>,
        default: Option<String>,
    },
    Number {
        min: u32,
        max: u32,
        default: Option<u32>,
    },
    OneNumberOf {
        values: Vec<u32>,
        default: Option<u32>,
    },
    /// Part of the type of the driver.
    Size {
        min: u32,
        max: u32,
        default: Option<u32>,
    },
}

/// For people, such as `25, 50, 100; 100 if it is missing`.
impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (values, default) = match self {
            Self::Flag { default } => ("true, false".into(), Some(default.to_string())),
            Self::OneOf { values, default } => (values.join(", "), default.clone()),
            Self::Number { min, max, default } | Self::Size { min, max, default } => {
                (format!("{min} to {max}"), default.map(|n| n.to_string()))
            }
            Self::OneNumberOf { values, default } => (
                list(values, |n| n.to_string()),
                default.map(|n| n.to_string()),
            ),
        };
        match default {
            Some(default) => write!(f, "{values}; {default} if it is missing"),
            None => write!(f, "{values}; it has to be there"),
        }
    }
}

pub(crate) fn list(numbers: &[u32], text: impl Fn(&u32) -> String) -> String {
    numbers.iter().map(text).collect::<Vec<_>>().join(", ")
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
    /// Those that the part can have on an I2C bus. Empty in version 1 of the driver interface.
    pub addresses: Vec<u32>,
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
    Pwm,
    /// Long and short pulses, for a strip of LEDs.
    Bits,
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
    pub(crate) fn read(text: &str) -> Option<Self> {
        let (name, version) = text.rsplit_once(".v")?;
        // Only one way to write it, so no `v01` and no `v+1`.
        let number = version.parse().ok().filter(|&n: &u32| n > 0)?;
        (name.split('.').all(is_word) && version == number.to_string()).then(|| Self {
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

    /// `None` if the package says nothing about Auris.
    pub(crate) fn open(
        file: &str,
        open: impl Fn(&str) -> Result<String, String>,
    ) -> Result<Option<Self>, Problem> {
        let file = File::open_any(file, open)?;
        let package = file.root().table("package")?;
        let metadata = package.table("metadata").ok();
        if !metadata.is_some_and(|metadata| metadata.has("auris")) {
            return Ok(None);
        }
        Self::from(&section(&file)?, &file).map(Some)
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
        // First, because a driver for another version can have settings that this one does not know.
        if kind == "driver" && adi(section)? == 2 {
            known.extend(["device", "options"]);
        }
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

fn adi(section: &Section) -> Result<u32, Problem> {
    let adi = section.number("adi", 1..=u32::MAX)?;
    if ADI.contains(&adi) {
        return Ok(adi);
    }
    let [first, last] = ADI;
    let text = format!(
        "the driver was made for version {adi} of the driver interface, but this version of Auris knows only {first} and {last}. Update Auris, or use an older version of the package"
    );
    Err(section.problem("adi", None, text))
}

fn driver(section: &Section) -> Result<Kind, Problem> {
    let table = section.table("bind")?;
    let old = adi(section)? == 1;
    let bind = table.keys().map(|name| {
        let binding = match old {
            true => binding,
            false => {
                name_of(&table, name, "a binding", &[])?;
                binding_2
            }
        };
        binding(name, &table.table(name)?)
    });
    let bind = bind.collect::<Result<Vec<_>, _>>()?;
    if bind.is_empty() {
        let text = "bind is empty. Say what the driver is connected to, such as bus.type = \"i2c\". A package that needs no pin and no bus is a library";
        return Err(section.problem("bind", None, text.into()));
    }
    let mut buses = bind.iter().filter(|b| b.part == Part::I2c);
    if let (false, Some(_), Some(second)) = (old, buses.next(), buses.next()) {
        let text = "a driver can have only one I2C bus, because a board file has one address for each device";
        return Err(table.problem(&second.name, None, text.into()));
    }
    Ok(Kind::Driver {
        module: if old { None } else { Some(module(section)?) },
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
        Part::Output | Part::Analog | Part::Pwm | Part::Bits => &["type", "optional"],
    })?;
    let flag = |key| Ok(section.has(key) && section.flag(key)?);
    Ok(Binding {
        name: name.into(),
        part: *part,
        exclusive: flag("exclusive")?,
        interrupt: flag("interrupt")?,
        optional: flag("optional")?,
        addresses: Vec::new(),
    })
}

/// In version 2 of the driver interface.
fn binding_2(name: &str, section: &Section) -> Result<Binding, Problem> {
    let word = section.text("type")?;
    let Some((_, part)) = PARTS_2.iter().find(|(known, _)| *known == word) else {
        let why = if PLANNED_PARTS_2.contains(&word) {
            format!("the type {word} is planned and does not work yet")
        } else if PARTS.iter().any(|(known, _)| *known == word) {
            format!(
                "a driver of version 2 of the driver interface cannot have the type {word}, because there is no common trait for it yet. Such a driver has to be part of Auris"
            )
        } else {
            format!("there is no type {word} for a binding")
        };
        let known: Vec<_> = PARTS_2.iter().map(|p| p.0).collect();
        let text = format!("{why}. The types are: {}", known.join(", "));
        return Err(section.problem("type", None, text));
    };
    for key in ["optional", "interrupt", "exclusive"] {
        if section.has(key) {
            let text = format!(
                "{key} does not work yet with version 2 of the driver interface. Remove it"
            );
            return Err(section.problem(key, None, text));
        }
    }
    let mut addresses = Vec::new();
    if *part == Part::I2c {
        section.only(&["type", "addresses"])?;
        addresses = section.numbers("addresses", 0x08..=0x77)?;
    } else {
        section.only(&["type"])?;
    }
    Ok(Binding {
        name: name.into(),
        part: *part,
        exclusive: false,
        interrupt: false,
        optional: false,
        addresses,
    })
}

fn module(section: &Section) -> Result<Module, Problem> {
    let device = section.text("device")?;
    let refuse = |text: String| Err(section.problem("device", None, text));
    if !device.starts_with(|c: char| c.is_ascii_uppercase())
        || !device.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return refuse(format!(
            "device is {device:?}, which cannot be the name of a Rust type. Write it like Veml7700"
        ));
    }
    if TYPES.contains(&device) {
        return refuse(format!(
            "device cannot be {device}, because that name has another meaning in every driver"
        ));
    }
    let provides = interfaces(section, "provides")?;
    if provides.is_empty() {
        let text = "provides is missing. Say what kind of device this is, such as provides = [\"light.v1\"]";
        return Err(section.problem("provides", None, text.into()));
    }
    let mut options = Vec::new();
    if section.has("options") {
        let table = section.table("options")?;
        // The names of its types.
        let mut types = vec![device.to_owned()];
        types.extend(TYPES.iter().map(|&name| name.into()));
        for name in table.keys() {
            name_of(&table, name, "an option", TAKEN)?;
            let option = option(&table.table(name)?)?;
            if let Choice::OneOf { .. } = option {
                let new = camel(name);
                if types.contains(&new) {
                    let text = format!(
                        "the option {name} would be the Rust type {new}, and the driver has that already. Choose another name"
                    );
                    return Err(table.problem(name, None, text));
                }
                types.push(new);
            }
            options.push((name.to_owned(), option));
        }
    }
    Ok(Module {
        device: device.into(),
        options,
    })
}

fn option(section: &Section) -> Result<Choice, Problem> {
    let kind = section.text("type")?;
    let limits = || {
        let min = section.number("min", 0..=u32::MAX)?;
        Ok((min, section.number("max", min..=u32::MAX)?))
    };
    let has_default = section.has("default");
    Ok(match kind {
        "flag" => {
            section.only(&["type", "default"])?;
            Choice::Flag {
                default: has_default && section.flag("default")?,
            }
        }
        "choice" => {
            section.only(&["type", "values", "default"])?;
            let values = texts(section, "values")?;
            if values.is_empty() {
                // For the message.
                section.texts("values")?;
            }
            let mut names = Vec::new();
            for value in &values {
                let is_plain = value.split('-').all(is_word);
                let name = if is_plain {
                    camel(value)
                } else {
                    String::new()
                };
                let why = if !is_plain {
                    "is no word in small letters, such as half-lux"
                } else if name == "Self" {
                    "is a word of Rust"
                } else if names.contains(&name) {
                    "is there twice, or looks the same in Rust as another one"
                } else {
                    names.push(name);
                    continue;
                };
                let text = format!("the value {value:?} {why}");
                return Err(section.problem("values", None, text));
            }
            let default = match has_default {
                true => Some(section.text("default")?.to_owned()),
                false => None,
            };
            if let Some(default) = &default
                && !values.contains(default)
            {
                let text = format!(
                    "default is {default}, but the values are: {}",
                    values.join(", ")
                );
                return Err(section.problem("default", None, text));
            }
            Choice::OneOf { values, default }
        }
        "number" if section.has("one_of") => {
            section.only(&["type", "one_of", "default"])?;
            let values = section.numbers("one_of", 0..=u32::MAX)?;
            let default = match has_default {
                true => Some(section.number("default", 0..=u32::MAX)?),
                false => None,
            };
            if let Some(default) = default.filter(|n| !values.contains(n)) {
                let known = list(&values, u32::to_string);
                let text = format!("default is {default}, but the numbers are: {known}");
                return Err(section.problem("default", None, text));
            }
            Choice::OneNumberOf { values, default }
        }
        "number" | "size" => {
            section.only(&["type", "min", "max", "default"])?;
            let (min, max) = limits()?;
            let default = match has_default {
                true => Some(section.number("default", min..=max)?),
                false => None,
            };
            match kind {
                "size" => Choice::Size { min, max, default },
                _ => Choice::Number { min, max, default },
            }
        }
        _ => {
            let text = format!(
                "there is no type {kind} for an option. The types are: {}",
                OPTIONS.join(", ")
            );
            return Err(section.problem("type", None, text));
        }
    })
}

/// Small letters, digits and _, so that nothing but a name gets into Rust code.
fn is_word(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_lowercase())
        && word
            .chars()
            .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
}

/// `half-lux` or `half_lux` as `HalfLux`.
pub(crate) fn camel(name: &str) -> String {
    let words = name.split(['-', '_']).filter(|word| !word.is_empty());
    words
        .map(|word| word[..1].to_ascii_uppercase() + &word[1..])
        .collect()
}

/// Checks the name of a table, which becomes a name in Rust.
fn name_of(section: &Section, name: &str, what: &str, taken: &[&str]) -> Result<(), Problem> {
    let why = if !is_word(name) {
        "Start with a letter from a to z, and use only a to z, 0 to 9 and _"
    } else if KEYWORDS.contains(&name) {
        "It is a word of Rust"
    } else if taken.contains(&name) {
        "Auris has a setting with that name for every device"
    } else {
        return Ok(());
    };
    let text = format!("{name:?} cannot be the name of {what}. {why}");
    Err(section.problem(name, None, text))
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
                Part::Pwm => (target.shared.pwm_outputs > 0, "a PWM output"),
                Part::Bits => (target.shared.bit_outputs > 0, "an output for bits"),
                Part::Input | Part::Output => return None,
            };
            (!there).then_some((&b.name, what))
        });
        if let Some((key, what)) = missing {
            let text = format!(
                "the package {name} needs {what}, but the target {} has none",
                target.id
            );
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
