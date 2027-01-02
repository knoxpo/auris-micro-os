//! What `/dev` of the shell shows, for each board file of the repository.

use std::{fs, path::Path};

use auris_board::{Dependency, Project, SETTINGS, Sources, lines, read_from};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Reads it as part of a project that has every driver of the repository.
fn read(folder: &Path, board: &str, more: &str) -> Result<Project, String> {
    let open = |file: &str| match file {
        SETTINGS => Ok(format!(
            "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"{board}\"\n"
        )),
        _ => {
            let text = fs::read_to_string(folder.join(file)).map_err(|e| e.to_string())?;
            Ok(if file == board { text + more } else { text })
        }
    };
    let dependencies = |_: &_| {
        let folders = ["drivers", "examples/packages"].map(|all| format!("{ROOT}/{all}"));
        let all = folders.iter().flat_map(|all| fs::read_dir(all).unwrap());
        let all = all.filter_map(|one| {
            let manifest = one.unwrap().path().join("Cargo.toml");
            let text = fs::read_to_string(&manifest).ok()?;
            let name = text.split("name = \"").nth(1)?.split('"').next()?;
            Some(Dependency {
                package: name.into(),
                crate_name: name.replace('-', "_"),
                manifest: manifest.to_str()?.into(),
            })
        });
        Ok(all.collect())
    };
    read_from(&Sources::new(&open, &dependencies)).map_err(|refused| lines(&refused.problems))
}

/// The devices, and the pins with their device.
type Shown = (Vec<[String; 4]>, Vec<(u8, String)>);

fn shown(project: &Project) -> Shown {
    let code = project.module();
    let list = code.split("::auris::__devices! {").nth(1).unwrap();
    let list = list.split("\n    }").next().unwrap();
    let (mut devices, mut pins) = (Vec::new(), Vec::new());
    for line in list.lines().filter(|line| !line.is_empty()) {
        let texts: Vec<_> = line
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        match line.split_once(" => ") {
            Some((pin, _)) => pins.push((
                pin.trim().trim_start_matches("gpio ").parse().unwrap(),
                texts[0].clone(),
            )),
            None => devices.push(texts.try_into().unwrap()),
        }
    }
    (devices, pins)
}

#[test]
fn every_device_of_every_board_file_is_there_by_name_and_by_pin() {
    let mut count = 0;
    let mut folders = vec![
        format!("{ROOT}/boards/esp32-devkit-v1"),
        format!("{ROOT}/examples/tested"),
    ];
    let examples = fs::read_dir(format!("{ROOT}/examples/esp32")).unwrap();
    folders.extend(examples.map(|e| e.unwrap().path().to_str().unwrap().to_owned()));
    for folder in folders {
        let folder = Path::new(&folder);
        for place in [folder.to_owned(), folder.join("boards")] {
            let Ok(files) = fs::read_dir(&place) else {
                continue;
            };
            for file in files.map(|file| file.unwrap().path()) {
                let text = fs::read_to_string(&file).unwrap_or_default();
                if file.extension().is_none_or(|e| e != "toml") || !text.contains("\n[board]") {
                    continue;
                }
                let path = file.strip_prefix(folder).unwrap().to_str().unwrap();
                let project = read(folder, path, "").unwrap_or_else(|e| panic!("{file:?}: {e}"));
                let (devices, pins) = shown(&project);
                // From the file itself, and not from what the checks made of it.
                let named = text.lines().filter_map(|line| {
                    let name = line.strip_prefix("[devices.")?;
                    name.split(']').next()?.split('.').next()
                });
                let mut named: Vec<_> = named.collect();
                let mut names: Vec<_> = devices.iter().map(|d| d[0].as_str()).collect();
                named.sort();
                named.dedup();
                names.sort();
                assert_eq!(names, named, "{file:?}");
                for (pin, name) in &pins {
                    let device = devices.iter().find(|d| d[0] == *name).expect("it is there");
                    let places = device[3].split([' ', ',']);
                    assert!(
                        places.into_iter().any(|p| p == format!("GPIO{pin}")),
                        "{file:?}: {device:?} has no pin {pin}"
                    );
                }
                let all = devices.iter().map(|d| d[3].matches("GPIO").count());
                assert_eq!(all.sum::<usize>(), pins.len(), "{file:?}");
                count += devices.len();
            }
        }
    }
    assert!(count > 30, "only {count} devices were found");
}

#[test]
fn a_device_has_its_driver_class_and_place() {
    let folder = format!("{ROOT}/examples/esp32/shell-test");
    let project = read(Path::new(&folder), "boards/pins.toml", "").unwrap();
    let (devices, pins) = shown(&project);
    let wanted = [
        ["boot", "auris-gpio-button", "not known", "GPIO25"],
        ["light", "auris-gpio-led", "light.v1", "GPIO23"],
        ["battery", "auris-adc-voltage", "not known", "GPIO35"],
    ];
    assert_eq!(devices, wanted);
    let pins: Vec<_> = pins.iter().map(|(pin, name)| (*pin, &name[..])).collect();
    assert_eq!(pins, [(23, "light"), (25, "boot"), (35, "battery")]);
}

#[test]
fn a_device_cannot_have_the_name_of_the_folder_of_the_pins() {
    let folder = format!("{ROOT}/examples/esp32/shell-test");
    let more = "\n[devices.gpio]\ndriver = \"auris-gpio-led\"\nbind = { output = 26 }\n";
    let why = read(Path::new(&folder), "boards/pins.toml", more)
        .err()
        .unwrap();
    assert!(
        why.contains(
            "gpio cannot be the name of a device, because /dev/gpio is the folder of the pins"
        ),
        "{why}"
    );
}
