//! Volumes: `[storage.<name>]` in the settings, and their places in flash, which `storage.lock` keeps.
//!
//! A volume that moved would lose the files of every device that has the program already. So the place of
//! each one is decided once, by the first build that sees it, and new ones go behind all others.

use std::fmt::Write;

use crate::{
    Problem,
    toml::{File, Section},
};

/// Beside the settings. It belongs in Git.
pub const LOCK: &str = "storage.lock";
pub const TABLE: &str = "storage";
/// The table of the lock with one table for each volume.
const PLACES: &str = "volumes";
const MAX_NAME: usize = 16;
/// What the file system takes. `crates/fs` has the same numbers.
const MIN_BLOCKS: u32 = 8;
const MAX_BLOCKS: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    /// Where it starts in the part of flash for volumes, in bytes.
    Flash {
        start: u32,
    },
    Ram,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub name: String,
    pub medium: Medium,
    /// In bytes.
    pub size: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    /// As in the settings.
    pub volumes: Vec<Volume>,
    /// Whether there is a file with the places.
    pub has_lock: bool,
    /// What that file has to be, if a volume is not in it yet.
    pub new_lock: Option<String>,
}

/// A place that is taken, in KiB.
struct Place {
    name: String,
    start: u32,
    size: u32,
}

impl Place {
    const fn end(&self) -> u32 {
        self.start + self.size
    }
}

/// Reads a size such as "256 KiB" or "1 MiB", in KiB.
fn kib(section: &Section, key: &str) -> Result<u32, Problem> {
    let text = section.text(key)?;
    let size = text.split_once(' ').and_then(|(number, unit)| {
        // `parse` would take a plus.
        let digits = number.bytes().all(|b| b.is_ascii_digit());
        let number: u32 = number.parse().ok().filter(|_| digits)?;
        match unit {
            "KiB" => Some(number),
            "MiB" => number.checked_mul(1024),
            _ => None,
        }
    });
    size.ok_or_else(|| {
        let text = format!("{key} is {text:?}, but has to be such as \"256 KiB\" or \"1 MiB\"");
        section.problem(key, None, text)
    })
}

impl Storage {
    /// `room` is how much flash there is for volumes, in KiB.
    pub fn read(
        section: &Section,
        room: u32,
        open: impl Fn(&str) -> Result<String, String>,
    ) -> Result<Self, Vec<Problem>> {
        let mut problems = Vec::new();
        let mut found = Vec::new();
        for name in section.keys() {
            match volume(section, name, room) {
                Ok((medium, size)) => found.push((name, medium, size)),
                Err(problem) => problems.push(problem),
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        // A program that has volumes only in RAM needs no such file.
        let in_flash = found.iter().any(|(_, is_flash, _)| *is_flash);
        let lock = match in_flash.then(|| open(LOCK)) {
            Some(Ok(text)) => Some(text),
            _ => None,
        };
        let has_lock = lock.is_some();
        let mut places = match lock {
            Some(text) => places(text, room).map_err(|problem| vec![problem])?,
            None => Vec::new(),
        };
        let known = places.len();
        let mut volumes = Vec::new();
        for (name, is_flash, size) in found {
            let medium = if is_flash {
                match place(section, name, size, room, &mut places) {
                    Ok(start) => Medium::Flash {
                        start: start * 1024,
                    },
                    Err(problem) => {
                        problems.push(problem);
                        continue;
                    }
                }
            } else {
                Medium::Ram
            };
            volumes.push(Volume {
                name: name.to_owned(),
                medium,
                size: size * 1024,
            });
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(Self {
            volumes,
            has_lock,
            new_lock: (places.len() > known).then(|| lock_text(&places)),
        })
    }

    /// The module `storage` of a program as Rust code. Refuses a volume whose place is not written down, because
    /// the next build could give it another one.
    pub fn module(&self) -> Result<String, String> {
        if self.volumes.is_empty() {
            return Err("auris.toml has no volume. Add a table such as [storage.data] with on = \"flash\" and size = \"256 KiB\"".into());
        }
        if self.new_lock.is_some() {
            return Err(format!(
                "{LOCK} does not have the place of each volume yet. `auris build` writes it"
            ));
        }
        let (mut statics, mut arms) = (String::new(), String::new());
        for (number, volume) in self.volumes.iter().enumerate() {
            let Volume { name, medium, size } = volume;
            let value = match medium {
                Medium::Flash { start } => format!("__in_flash({start:#x}, {size:#x}, &MODULE)"),
                Medium::Ram => {
                    let _ = write!(
                        statics,
                        "
    static MEMORY_{number}: ::auris::Mutex<[u8; {size}]> = ::auris::Mutex::new([0; {size}]);"
                    );
                    format!("__in_ram(&MEMORY_{number})")
                }
            };
            let _ = write!(
                statics,
                "
    #[allow(dead_code)]
    pub static VOLUME_{number}: Volume = Volume::{value};"
            );
            let _ = write!(
                arms,
                "
        ({name:?}) => {{ &$crate::storage::VOLUME_{number} }};"
            );
        }
        let commands: String = (self.volumes.iter().enumerate())
            .map(|(number, volume)| format!("{:?} => VOLUME_{number}, ", volume.name))
            .collect();
        let names: Vec<_> = self.volumes.iter().map(|v| v.name.as_str()).collect();
        let other = format!(
            "this takes the name of a volume in auris.toml, in quotes. The volumes are: {}",
            names.join(", ")
        );
        Ok(format!(
            "    #[allow(unused_imports)]
    pub use ::auris::storage::{{Entry, Error, File, Files, List, Open, Volume}};
    #[allow(dead_code)]
    static MODULE: u8 = 0;{statics}
    macro_rules! __volume {{{arms}
        ($($other:tt)*) => {{ ::core::compile_error!({other:?}) }};
    }}
    #[allow(unused_imports)]
    pub(crate) use __volume as volume;
    #[allow(unused_macros)]
    macro_rules! __mount {{
        ($cx:expr, $name:tt) => {{ $crate::storage::volume!($name).mount($cx) }};
    }}
    #[allow(unused_imports)]
    pub(crate) use __mount as mount;
    ::auris::__storage_commands! {{ {commands}}}
"
        ))
    }
}

fn check_name(section: &Section, name: &str) -> Result<(), Problem> {
    let fits = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name.chars().all(fits)
        || name.len() > MAX_NAME
    {
        let text = format!(
            "the name of a volume has at most {MAX_NAME} characters, which are small letters, digits, - and _, and starts with a letter"
        );
        return Err(section.problem(name, None, text));
    }
    Ok(())
}

/// Whether it is in flash, and its size in KiB.
fn volume(section: &Section, name: &str, room: u32) -> Result<(bool, u32), Problem> {
    check_name(section, name)?;
    let volume = section.table(name)?;
    volume.only(&["on", "size"])?;
    let is_flash = match volume.text("on")? {
        "flash" => true,
        "ram" => false,
        other => {
            let text = format!(
                "on is {other:?}, but has to be \"flash\" or \"ram\". Other devices do not work yet"
            );
            return Err(volume.problem("on", None, text));
        }
    };
    if is_flash && room == 0 {
        let text = "this profile has no room for volumes in flash on this target. Use on = \"ram\", or the profile micro on a target with 4MB of flash";
        return Err(volume.problem("on", None, text.into()));
    }
    let size = kib(&volume, "size")?;
    // Of 512 bytes in RAM, so two of them are the smallest step that a size can have.
    let (step, least, most) = if is_flash {
        (4, 4 * MIN_BLOCKS, 4 * MAX_BLOCKS)
    } else {
        (1, MIN_BLOCKS / 2, MAX_BLOCKS / 2)
    };
    if size % step != 0 || !(least..=most).contains(&size) {
        let whole = if is_flash { ", in steps of 4" } else { "" };
        let text = format!(
            "a volume in {} has {least} to {most} KiB{whole}, and not {size}",
            if is_flash { "flash" } else { "RAM" }
        );
        return Err(volume.problem("size", None, text));
    }
    Ok((is_flash, size))
}

/// Where a volume starts. A new one gets the place behind all others.
fn place(
    section: &Section,
    name: &str,
    size: u32,
    room: u32,
    places: &mut Vec<Place>,
) -> Result<u32, Problem> {
    let volume = section.table(name)?;
    if let Some(place) = places.iter().find(|place| place.name == name) {
        if place.size == size {
            return Ok(place.start);
        }
        let text = format!(
            "{LOCK} says that {name} has {} KiB, and not {size}. A volume cannot change its size, because devices have their files in it. Use another name for a volume with another size",
            place.size
        );
        return Err(volume.problem("size", None, text));
    }
    let start = places.iter().map(Place::end).max().unwrap_or(0);
    if size > room - start {
        let text = format!(
            "{name} does not fit. Of the {room} KiB for volumes, {} are free behind the others. {LOCK} has all of them, also those that are not in the settings any more",
            room - start
        );
        return Err(volume.problem("size", None, text));
    }
    places.push(Place {
        name: name.to_owned(),
        start,
        size,
    });
    Ok(start)
}

/// Reads the lock. Somebody can have joined two versions of it by hand, so it is checked as all files are.
fn places(text: String, room: u32) -> Result<Vec<Place>, Problem> {
    let file = File::parse(LOCK, text)?;
    let root = file.root();
    root.only(&["schema", PLACES])?;
    let table = root.table(PLACES)?;
    let mut places = Vec::<Place>::new();
    for name in table.keys() {
        check_name(&table, name)?;
        let entry = table.table(name)?;
        entry.only(&["start", "size"])?;
        let (start, size) = (kib(&entry, "start")?, kib(&entry, "size")?);
        let wrong = |text| Err(entry.problem("start", None, text));
        if start % 4 != 0 || size % 4 != 0 || size == 0 || start > room || size > room - start {
            return wrong(format!(
                "{name} is not inside of the {room} KiB for volumes"
            ));
        }
        let place = Place {
            name: name.to_owned(),
            start,
            size,
        };
        if let Some(other) = (places.iter()).find(|o| start < o.end() && o.start < place.end()) {
            return wrong(format!(
                "{name} and {} overlap. Take this file from the version that devices have, and let `auris build` add the newer volume",
                other.name
            ));
        }
        places.push(place);
    }
    Ok(places)
}

fn lock_text(places: &[Place]) -> String {
    let mut text = format!(
        "# Where each volume is in the part of flash for volumes. `auris build` adds new ones. Keep this file in\n\
         # Git and do not change it: devices have their files at these places.\n\
         schema = 1\n\n[{PLACES}]\n"
    );
    for Place { name, start, size } in places {
        let _ = writeln!(
            text,
            "{name} = {{ start = \"{start} KiB\", size = \"{size} KiB\" }}"
        );
    }
    text
}
