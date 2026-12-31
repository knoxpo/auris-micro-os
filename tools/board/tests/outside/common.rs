//! A project with packages that hold a driver, without any file on the disk.
#![allow(dead_code)]

use auris_board::{
    Dependency, Project, SETTINGS, Sources,
    classes::{CLASSES, Classes},
    lines, read_from,
};

/// The line of the first device is 9.
pub const BOARD: &str = "schema = 1
[board]
name = \"Room\"
target = \"esp32-wroom-32\"
[buses.i2c0]
type = \"i2c\"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
";

pub fn try_read_with(
    classes: &Classes,
    devices: &str,
    packages: &[(&str, &str)],
) -> Result<Project, String> {
    let board = format!("{BOARD}{devices}");
    let open = |file: &str| match file {
        SETTINGS => Ok("schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n".into()),
        "board.toml" => Ok(board.clone()),
        _ => {
            let found = packages.iter().find(|(name, _)| *name == file);
            found
                .map(|(_, text)| (*text).to_owned())
                .ok_or("no such file".to_owned())
        }
    };
    let dependencies = |_: &_| {
        let all = packages.iter().map(|(name, _)| Dependency {
            package: name.replace('_', "-"),
            crate_name: (*name).into(),
            manifest: (*name).into(),
        });
        Ok(all.collect())
    };
    let sources = Sources {
        classes,
        ..Sources::new(&open, &dependencies)
    };
    read_from(&sources).map_err(|refused| lines(&refused.problems))
}

pub fn try_read(devices: &str, packages: &[(&str, &str)]) -> Result<Project, String> {
    try_read_with(&CLASSES, devices, packages)
}

/// Compares the module with the file that the compiler got. If a change is wanted, look at each line and
/// put the new text into the file.
#[track_caller]
pub fn same(project: Result<Project, String>, file: &str, compiled: &str) {
    let module = project.unwrap_or_else(|e| panic!("{e}")).module();
    if module != compiled {
        let new = std::env::temp_dir().join(file.replace('/', "-"));
        std::fs::write(&new, &module).unwrap();
        panic!(
            "tests/outside/{file} is old. The new one is in {}",
            new.display()
        );
    }
}
