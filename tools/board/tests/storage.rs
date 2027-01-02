//! Volumes in `auris.toml` and their places in `storage.lock`: what is accepted, what is refused, and the code that
//! a program gets.

use auris_board::{LOCK, Medium, Project, Refused, SETTINGS, TARGETS, lines, read_with};

const BOARD: &str = "schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n";
const DATA: &str = "[storage.data]\non = \"flash\"\nsize = \"256 KiB\"\n";
const MORE: &str = "[storage.more]\non = \"flash\"\nsize = \"1 MiB\"\n";
const SCRATCH: &str = "[storage.scratch]\non = \"ram\"\nsize = \"8 KiB\"\n";

fn read_as(profile: &str, volumes: &str, lock: Option<&str>) -> Result<Project, Refused> {
    let open = |file: &str| match file {
        SETTINGS => Ok(format!(
            "schema = 1\n[app]\nprofile = \"{profile}\"\nboard = \"board.toml\"\n{volumes}"
        )),
        "board.toml" => Ok(BOARD.to_owned()),
        LOCK => lock.map(str::to_owned).ok_or("no such file".to_owned()),
        _ => Err("no such file".to_owned()),
    };
    read_with(open, TARGETS)
}

fn read(volumes: &str, lock: Option<&str>) -> Result<Project, Refused> {
    read_as("micro", volumes, lock)
}

fn lock(places: &str) -> String {
    format!("schema = 1\n[volumes]\n{places}")
}

fn refused(volumes: &str, lock: Option<&str>, texts: &[&str]) {
    let text = lines(&read(volumes, lock).unwrap_err().problems);
    assert!(
        texts.iter().all(|t| text.contains(t)),
        "{texts:?} is not in: {text}"
    );
}

fn places(project: &Project) -> Vec<(&str, Medium, u32)> {
    let volumes = project.storage.volumes.iter();
    volumes.map(|v| (&*v.name, v.medium, v.size)).collect()
}

#[test]
fn places_are_given_once_and_stay() {
    let first = read(DATA, None).unwrap();
    let text = first.storage.new_lock.as_deref().unwrap();
    assert!(!first.storage.has_lock);
    assert!(text.contains("data = { start = \"0 KiB\", size = \"256 KiB\" }"));

    // Nothing is new, so nothing is written.
    let again = read(DATA, Some(text)).unwrap();
    assert!(again.storage.has_lock && again.storage.new_lock.is_none());

    // A new one goes behind the others, also if it comes first in the settings.
    let second = read(&format!("{MORE}{SCRATCH}{DATA}"), Some(text)).unwrap();
    let data = ("data", Medium::Flash { start: 0 }, 0x4_0000);
    let more = ("more", Medium::Flash { start: 0x4_0000 }, 0x10_0000);
    let scratch = ("scratch", Medium::Ram, 0x2000);
    assert_eq!(places(&second), [more, scratch, data]);

    // The place of one that is gone stays taken. Devices may still have its files.
    let text = second.storage.new_lock.as_deref().unwrap();
    let other = MORE.replace("more", "other").replace("1 MiB", "128 KiB");
    let third = read(&format!("{DATA}{other}"), Some(text)).unwrap();
    let place = Medium::Flash { start: 0x14_0000 };
    assert_eq!(places(&third), [data, ("other", place, 0x2_0000)]);
    assert!(third.storage.new_lock.unwrap().contains("more = "));
}

#[test]
fn volumes_in_ram_need_no_place() {
    for profile in ["nano", "micro"] {
        let project = read_as(profile, SCRATCH, None).unwrap();
        assert!(project.storage.new_lock.is_none());
        // The program is not compiled again because of a file that is not there.
        assert!(!project.files.iter().any(|f| f == LOCK));
    }
    let refused = read_as("nano", DATA, None).unwrap_err();
    assert!(lines(&refused.problems).contains("auris.toml:6: this profile has no room"));
}

#[test]
fn a_wrong_volume_is_refused_with_its_line() {
    for (from, to, texts) in [
        ("\"flash\"", "\"card\"", ["auris.toml:6:", "on is \"card\""]),
        (
            "\"256 KiB\"",
            "\"256KB\"",
            ["auris.toml:7:", "such as \"256 KiB\""],
        ),
        ("\"256 KiB\"", "\"+256 KiB\"", ["auris.toml:7:", "such as"]),
        (
            "\"256 KiB\"",
            "\"9999999 MiB\"",
            ["auris.toml:7:", "such as"],
        ),
        ("\"256 KiB\"", "256", ["auris.toml:7:", "text in quotes"]),
        (
            "\"256 KiB\"",
            "\"30 KiB\"",
            ["auris.toml:7:", "32 to 2048 KiB"],
        ),
        (
            "\"256 KiB\"",
            "\"34 KiB\"",
            ["auris.toml:7:", "in steps of 4"],
        ),
        (
            "\"256 KiB\"",
            "\"4 MiB\"",
            ["auris.toml:7:", "32 to 2048 KiB"],
        ),
        ("size", "bytes", ["auris.toml:7:", "unknown setting bytes"]),
        ("data", "Data", ["auris.toml:5:", "small letters"]),
        ("data", "\"a b\"", ["auris.toml:5:", "small letters"]),
        (
            "data",
            "a2345678901234567",
            ["auris.toml:5:", "at most 16 characters"],
        ),
    ] {
        refused(&DATA.replacen(from, to, 1), None, &texts);
    }
    refused(
        &SCRATCH.replace('8', "3"),
        None,
        &["in RAM has 4 to 256 KiB, and not 3"],
    );
    refused(
        "[services.storage]\n",
        None,
        &["auris.toml:5:", "[storage.data]"],
    );
    refused(
        &format!("{MORE}{}", MORE.replace("more", "most")).replace("1 MiB", "1028 KiB"),
        None,
        &["most does not fit", "1020 are free"],
    );
}

#[test]
fn a_place_that_changed_is_refused() {
    let known = lock("data = { start = \"0 KiB\", size = \"128 KiB\" }\n");
    refused(
        DATA,
        Some(&known),
        &["auris.toml:7:", "has 128 KiB, and not 256"],
    );
    for (places, texts) in [
        (
            "a = { start = \"0 KiB\", size = \"64 KiB\" }\nb = { start = \"60 KiB\", size = \"64 KiB\" }",
            ["storage.lock:4:", "b and a overlap"],
        ),
        (
            "a = { start = \"2016 KiB\", size = \"64 KiB\" }",
            ["storage.lock:3:", "not inside"],
        ),
        (
            "a = { start = \"2 KiB\", size = \"64 KiB\" }",
            ["storage.lock:3:", "not inside"],
        ),
        (
            "a = { start = \"0 KiB\" }",
            ["storage.lock:3:", "size in [volumes.a] is missing"],
        ),
        (
            "\"my data\" = { start = \"0 KiB\", size = \"64 KiB\" }",
            ["storage.lock:3:", "small letters"],
        ),
        ("<<<<<<< HEAD", ["storage.lock:3:", "not valid TOML"]),
    ] {
        refused(DATA, Some(&lock(places)), &texts);
    }
    // An empty file is no reason to begin again.
    refused(DATA, Some(""), &["storage.lock", "schema is missing"]);
}

#[test]
fn the_module_has_each_volume() {
    let project = read(
        &format!("{DATA}{SCRATCH}"),
        Some(&lock("data = { start = \"64 KiB\", size = \"256 KiB\" }")),
    )
    .unwrap();
    let code = project.storage.module().unwrap();
    for text in [
        "VOLUME_0: Volume = Volume::__in_flash(0x10000, 0x40000, &MODULE);",
        "MEMORY_1: ::auris::Mutex<[u8; 8192]>",
        "VOLUME_1: Volume = Volume::__in_ram(&MEMORY_1);",
        "(\"data\") => { &$crate::storage::VOLUME_0 };",
        "The volumes are: data, scratch",
        "__storage_commands! { \"data\" => VOLUME_0, \"scratch\" => VOLUME_1, }",
    ] {
        assert!(code.contains(text), "{text} is not in: {code}");
    }
    // Another build could give another place, so nothing runs before the place is written down.
    let module = |volumes| read(volumes, None).unwrap().storage.module();
    assert!(module(DATA).unwrap_err().contains("`auris build`"));
    assert!(module("").unwrap_err().contains("has no volume"));
}
