//! `/dev`, made by the macro that the board module calls.
#![cfg(feature = "shell")]

use core::fmt::Write;

use auris::tree::{__Key as Key, __Tree as Tree};
use auris_names::{Error, Source};

auris::__devices! {
    "lamp": "acme-rgb", "light.color.v1", "red GPIO4, green GPIO5";
    "room": "acme-lux", "not known", "i2c0";
    gpio 4 => "lamp";
    gpio 5 => "lamp";
}

static TREE: Tree<Key> = Tree::new(&[__DEV]);

/// Fails as soon as something asks for more than the texts of the table.
struct Nothing;

impl Source<Key> for Nothing {
    fn read(&mut self, key: Key, _: u16, out: &mut dyn Write) -> Result<(), Error> {
        let Key::Text(text) = key else {
            panic!("{key:?} is no text of the table");
        };
        Ok(out.write_str(text)?)
    }
    fn next(&mut self, key: Key, _: u16) -> Option<u16> {
        panic!("{key:?} was asked for its numbers");
    }
}

fn value(path: &str) -> Result<String, Error> {
    let mut text = String::new();
    TREE.find(&mut Nothing, path)?
        .read(&mut Nothing, &mut text)?;
    Ok(text)
}

#[test]
fn the_name_and_each_pin_lead_to_one_entry() {
    let id = |path: &str| TREE.find(&mut Nothing, path).map(|found| found.id()).ok();
    for pin in ["4", "5"] {
        assert!(id("/dev/lamp").is_some());
        assert_eq!(id(&format!("/dev/gpio/{pin}")), id("/dev/lamp"));
        assert_eq!(
            id(&format!("/dev/gpio/{pin}/driver")),
            id("/dev/lamp/driver")
        );
    }
    assert_ne!(id("/dev/lamp"), id("/dev/room"));
}

#[test]
fn values_are_those_of_the_board_file() {
    for folder in ["/dev/lamp", "/dev/gpio/4"] {
        assert_eq!(value(&format!("{folder}/class")).unwrap(), "light.color.v1");
        assert_eq!(value(&format!("{folder}/driver")).unwrap(), "acme-rgb");
        assert_eq!(
            value(&format!("{folder}/pins")).unwrap(),
            "red GPIO4, green GPIO5"
        );
    }
    assert_eq!(value("/dev/room/class").unwrap(), "not known");
}

#[test]
fn nothing_else_is_there() {
    for path in [
        "/dev/fan",
        "/dev/gpio/6",
        "/dev/gpio/04",
        "/dev/lamp/state",
        "/dev/mem",
    ] {
        assert_eq!(value(path), Err(Error::NotFound), "{path}");
    }
}
