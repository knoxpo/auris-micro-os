//! `auris driver new` and `auris driver test`: a package for a driver of your own, outside a project.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
};

use auris_board::Package;

use crate::{
    choice::{Tool, Wanted},
    commands::{Options, did_you_mean},
    new,
    output::{Failure, array, object, string},
    project, prompt, toolchain, ui,
};

const README: &str = include_str!("../template/driver/README.md.in");
const MANIFEST: &str = "Cargo.toml";

pub struct Kind {
    pub id: &'static str,
    /// One line, for lists.
    pub about: &'static str,
    /// The first line of the README.
    readme: &'static str,
    /// Path in the package, and what is there.
    files: &'static [(&'static str, &'static str)],
    /// What a project has in its board file and in its program.
    wiring: &'static str,
    usage: &'static str,
}

macro_rules! template {
    ($file:literal) => {
        include_str!(concat!("../template/driver/", $file))
    };
}

const BUS: &str = "\
[buses.i2c0]
type = \"i2c\"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700
";
const ANY_ON_I2C: &str = "
[devices.part]
driver = \"auris-i2c-device\"
bind = { bus = \"i2c0\" }
address = 0x44
";
const MADE_BY_THE_PROGRAM: &str = "\
let mut clock = auris::wiring::ThreadClock::new(&cx);
let mut part = {crate}::{type}::new(board.part.bus.in_thread(&cx), board.part.address);
auris::println!(\"{:?}\", part.measure(&mut clock));
";

pub const KINDS: &[Kind] = &[
    Kind {
        id: "light",
        about: "a light on a pin, which a board file can name",
        readme: "A driver for a light on a pin, for Auris. It provides `light.v1`.",
        files: &[
            (MANIFEST, template!("light/Cargo.toml.in")),
            ("src/lib.rs", template!("light/lib.rs")),
            ("src/tests.rs", template!("light/tests.rs")),
        ],
        wiring: "
[devices.lamp]
class = \"light.v1\"
driver = \"{name}\"
bind = { output = 23 }
inverted = false
",
        usage: "\
use auris::device::{light::v1::Light, wait};

let mut lamp = board.lamp.in_thread(&cx);
auris::println!(\"{:?}\", wait(lamp.turn(true)));
",
    },
    Kind {
        id: "dimmable-light",
        about: "a light with a brightness on PWM, which a board file can name",
        readme: "\
A driver for a light with a brightness on a PWM output, for Auris. It provides `light.v1` and `light.dim.v1`.",
        files: &[
            (MANIFEST, template!("dimmable-light/Cargo.toml.in")),
            ("src/lib.rs", template!("dimmable-light/lib.rs")),
            ("src/tests.rs", template!("dimmable-light/tests.rs")),
        ],
        wiring: "
[devices.lamp]
class = \"light.dim.v1\"
driver = \"{name}\"
bind = { output = 13 }
frequency_hz = 1000
",
        usage: "\
use auris::device::{
    light::v1::{Brightness, Dim, Light},
    wait,
};

let mut lamp = board.lamp.in_thread(&cx);
auris::println!(\"{:?}\", wait(lamp.turn(true)));
auris::println!(\"{:?}\", wait(lamp.set_brightness(Brightness::percent(20))));
",
    },
    Kind {
        id: "light-sensor",
        about: "a light sensor on I2C, which a board file can name",
        readme: "A driver for a light sensor on I2C, for Auris. It provides `sensor.light.v1`.",
        files: &[
            (MANIFEST, template!("light-sensor/Cargo.toml.in")),
            ("src/lib.rs", template!("light-sensor/lib.rs")),
            ("src/tests.rs", template!("light-sensor/tests.rs")),
        ],
        wiring: "{bus}
[devices.room]
class = \"sensor.light.v1\"
driver = \"{name}\"
bind = { bus = \"i2c0\" }
address = 0x44
exposure = \"long\"
",
        usage: "\
use auris::device::{light_sensor::v1::LightSensor, wait};

let mut room = board.room.in_thread(&cx);
auris::println!(\"{:?}\", wait(room.measure_light()));
",
    },
    Kind {
        id: "i2c",
        about: "any other part on I2C, which the program makes",
        readme: "A driver for a part on I2C. It needs only `embedded-hal`, so it also works outside Auris.",
        files: &[
            (MANIFEST, template!("i2c/Cargo.toml.in")),
            ("src/lib.rs", template!("i2c/lib.rs")),
            ("src/tests.rs", template!("i2c/tests.rs")),
        ],
        wiring: "{bus}{any}",
        usage: MADE_BY_THE_PROGRAM,
    },
    Kind {
        id: "spi",
        about: "any part on SPI, which the program makes",
        readme: "A driver for a part on SPI. It needs only `embedded-hal`, so it also works outside Auris.",
        files: &[
            (MANIFEST, template!("spi/Cargo.toml.in")),
            ("src/lib.rs", template!("spi/lib.rs")),
            ("src/tests.rs", template!("spi/tests.rs")),
        ],
        wiring: "
[buses.spi2]
type = \"spi\"
bind = { sck = 18, mosi = 23, miso = 19 }

[devices.part]
driver = \"auris-spi-device\"
bind = { bus = \"spi2\", cs = 21 }
frequency_hz = 1000000
mode = 0
",
        usage: "\
let mut clock = auris::wiring::ThreadClock::new(&cx);
let mut part = {crate}::{type}::new(board.part.in_thread(&cx));
auris::println!(\"{:?}\", part.measure(&mut clock));
",
    },
    Kind {
        id: "c",
        about: "any part on I2C, for code in C, which the program makes",
        readme: "\
A driver in C for a part on I2C, for Auris, with an adapter in Rust.

**C code shares the memory of the firmware and can corrupt it.**",
        files: &[
            (MANIFEST, template!("c/Cargo.toml.in")),
            ("build.rs", template!("c/build.rs")),
            ("src/lib.rs", template!("c/lib.rs")),
            ("src/driver.h", template!("c/driver.h")),
            ("src/driver.c", template!("c/driver.c")),
            ("src/tests.rs", template!("c/tests.rs")),
        ],
        wiring: "{bus}{any}",
        usage: MADE_BY_THE_PROGRAM,
    },
];

pub fn new(options: &Options, json: bool) -> Result<String, Failure> {
    let ask = prompt::allowed();
    // As in `auris new`, everything that is there is checked before the first question.
    let name = options.word.clone();
    match &name {
        Some(name) => check_name(name)?,
        None if ask => {}
        None => {
            let message = "the name is missing, such as in `auris driver new acme-opt3001`";
            return Err(Failure::usage(message));
        }
    }
    let kind = options.value("--kind").map(find).transpose()?;
    if kind.is_none() && !ask {
        let message = format!("--kind is missing. The kinds are: {}", ids());
        return Err(Failure::usage(message));
    }
    let auris = new::auris_folder(options.value("--os-path"), ask)?;
    let asked = name.is_none() || kind.is_none();
    let name = match name {
        Some(name) => name,
        None => prompt::text("What is the driver called?", "acme-opt3001", check_name)?,
    };
    let kind = match kind {
        Some(kind) => kind,
        None => {
            let items = KINDS.iter();
            let items: Vec<_> = items
                .map(|kind| (kind.id, kind.id.to_owned(), kind.about.to_owned()))
                .collect();
            find(prompt::select("What is it for?", &items, None)?)?
        }
    };

    let files = package(&name, kind, auris.as_deref());
    new::write_project(Path::new(&name), &files)?;
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(&name)),
            ("kind", string(kind.id)),
            ("files", array(files.iter().map(|(path, _)| string(path)))),
        ]));
    }
    let mut text = ui::result(&format!("Created {name}\n  kind  {}", kind.id));
    if asked {
        let mut again = vec!["driver", "new", &name, "--kind", kind.id];
        if let Some(path) = &auris {
            again.extend(["--os-path", path]);
        }
        text += &format!("\nThe same without questions:\n  {}", ui::command(&again));
    }
    let test = ui::command(&["driver", "test"]);
    Ok(text
        + &format!(
            "\nNext:\n  cd {name}\n  {test}\nThen change src/lib.rs to your part. README.md shows how a project uses it"
        ))
}

pub fn test(_: &Options, json: bool) -> Result<String, Failure> {
    let folder = here()?;
    let mut cargo = toolchain::cargo()?;
    // The output of the tests is no result of this command.
    let tests = cargo
        .arg("test")
        .current_dir(&folder)
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .status()
        .map_err(|e| Failure::failed(format!("cannot start Cargo: {e}")))?;
    if !tests.success() {
        return Err(Failure::failed(
            "the tests of the driver did not pass. What went wrong is above",
        ));
    }
    let name = project::name(&folder);
    Ok(match json {
        true => object(&[("ok", "true".into()), ("name", string(&name))]),
        false => ui::result(&format!("{name} passed its tests on this computer")),
    })
}

/// The folder of the driver around the current one, if its settings are right.
fn here() -> Result<PathBuf, Failure> {
    let here = project::here()?;
    let none = || {
        Failure::usage(format!(
            "there is no driver in {} or above it. `auris driver new` starts one. For the tests of a project, use `auris test`",
            here.display()
        ))
    };
    let folder = here.ancestors().find(|f| f.join(MANIFEST).is_file());
    let folder = folder.ok_or_else(none)?;
    let text = fs::read_to_string(folder.join(MANIFEST))
        .map_err(|e| Failure::failed(format!("cannot read {MANIFEST}: {e}")))?;
    let settings = text.parse::<toml_edit::Document<String>>().ok();
    let about = settings
        .as_ref()
        .and_then(|m| m.get("package")?.get("metadata")?.get("auris"));
    // A Cargo.toml that is no TOML has its line in the message of the check.
    if settings.is_some() && about.is_none() {
        return Err(none());
    }
    Package::read(MANIFEST, text).map_err(|problem| Failure::failed(problem.to_string()))?;
    Ok(folder.to_owned())
}

fn find(id: &str) -> Result<&'static Kind, Failure> {
    KINDS.iter().find(|kind| kind.id == id).ok_or_else(|| {
        Failure::usage(format!(
            "there is no kind {id}.{} The kinds are: {}",
            did_you_mean(id, KINDS.iter().map(|kind| kind.id)),
            ids()
        ))
    })
}

fn ids() -> String {
    let ids: Vec<_> = KINDS.iter().map(|kind| kind.id).collect();
    ids.join(", ")
}

fn check_name(name: &str) -> Result<(), Failure> {
    new::check_crate_name(name, "driver", "driver")?;
    if let Some(rest) = name.strip_prefix("auris-") {
        return Err(Failure::usage(format!(
            "{name} cannot be a driver name, because the names with auris- belong to Auris. Take a prefix of your own, such as acme-{rest}"
        )));
    }
    new::check_free(name)
}

/// The name without the prefix, as Rust writes a type: `Opt3001` for `acme-opt3001`.
fn type_name(name: &str, code: &str) -> String {
    let rest = name.split_once('-').map_or(name, |(_, rest)| rest);
    let start = |c: char| c.is_ascii_lowercase();
    let words = if rest.starts_with(start) { rest } else { name };
    let mut found = String::new();
    for word in words.split(['-', '_']) {
        let mut letters = word.chars();
        found.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        found.extend(letters);
    }
    // Such as `Light`, which is a trait there already.
    let mut taken = code.split(|c: char| !c.is_ascii_alphanumeric());
    if taken.any(|word| word == found) {
        found += "Driver";
    }
    found
}

fn package(name: &str, kind: &Kind, auris: Option<&str>) -> Vec<new::File> {
    let word = name.replace('-', "_");
    let code: String = kind.files.iter().map(|(_, text)| *text).collect();
    let type_name = type_name(name, &code);
    let device = new::dependency_on("crates/device", auris);
    let auris_c = new::dependency_on("tools/c", auris);
    let fill = |text: &str| {
        text.replace("{about}", kind.readme)
            .replace("{wiring}", kind.wiring.trim_start())
            .replace("{usage}", kind.usage)
            .replace("{bus}", BUS)
            .replace("{any}", ANY_ON_I2C)
            .replace("{name}", name)
            .replace("{type}", &type_name)
            .replace("{crate}", &word)
            .replace("{c}", &word)
            .replace("{C}", &word.to_ascii_uppercase())
            .replace("{device}", &device)
            .replace("{auris_c}", &auris_c)
    };
    let mut files: Vec<new::File> = kind
        .files
        .iter()
        .map(|(path, text)| ((*path).into(), fill(text)))
        .collect();
    files.extend([
        ("README.md".into(), fill(README)),
        ("Cargo.lock".into(), new::LOCKFILE.into()),
        (
            "rust-toolchain.toml".into(),
            new::toolchain(&Wanted::release(Tool::Compiler)),
        ),
        (".gitignore".into(), "/target\n".into()),
    ]);
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_gets_a_name_that_is_free() {
        for (name, expected) in [
            ("acme-opt3001", "Opt3001"),
            ("acme-soil-probe_2", "SoilProbe2"),
            ("lamp", "Lamp"),
            ("acme-74hc595", "Acme74hc595"),
            ("acme-", "Acme"),
            ("acme-light", "LightDriver"),
            ("acme-t", "TDriver"),
        ] {
            assert_eq!(type_name(name, "impl<P, T> Light for X"), expected);
        }
    }

    /// A placeholder that nobody fills would only show in the package of somebody.
    #[test]
    fn every_template_is_filled_and_its_settings_are_right() {
        for kind in KINDS {
            for (path, text) in package("acme-part", kind, Some("/auris")) {
                for word in [
                    "name", "type", "crate", "c", "C", "device", "auris_c", "bus",
                ] {
                    let left = format!("{{{word}}}");
                    assert!(!text.contains(&left), "{left} in {path} of {}", kind.id);
                }
                if path == MANIFEST {
                    Package::read(&path, text).unwrap();
                }
            }
        }
    }
}
