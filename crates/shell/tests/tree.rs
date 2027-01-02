//! The tree of names with a pretended device. Each value has to be the one that the built-in commands show.

use auris_crash::Record;
use auris_names::{Entry, Node, Tree};
use auris_shell::{
    Activity, Commands, Device, Error, NotChanged, Shell, State, Thread,
    tree::{
        BOOT, Facts, Key,
        Look::{self, Cat, Ls, Stat},
        PROC, SYS, look,
    },
};

static TREE: Tree<Key> = Tree::new(&[
    Entry::new("boot", BOOT),
    // As `auris::board!` makes it from a board file.
    Entry::new(
        "dev",
        Node::Folder(&[
            Entry::new(
                "light",
                Node::Folder(&[
                    Entry::new("class", Node::Value(Key::Text(&"light.v1"))),
                    Entry::new("driver", Node::Value(Key::Text(&"auris-gpio-led"))),
                    Entry::new("pins", Node::Value(Key::Text(&"GPIO23"))),
                ]),
            ),
            Entry::new(
                "gpio",
                Node::Folder(&[Entry::new("23", Node::Same("/dev/light"))]),
            ),
        ]),
    ),
    Entry::new(
        "mnt",
        Node::Folder(&[Entry::new("data", Node::Outside(Key::Files))]),
    ),
    Entry::new("proc", PROC),
    Entry::new("sys", SYS),
]);

struct Chip {
    version: Option<([u16; 3], State)>,
    slot: Option<char>,
}

fn chip() -> Chip {
    Chip {
        version: Some(([1, 20, 3], State::Confirmed)),
        slot: Some('b'),
    }
}

impl Device for Chip {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        self.version
    }

    fn uptime(&mut self) -> u64 {
        3_723_000_000
    }

    fn threads(&mut self, each: &mut dyn FnMut(usize, Thread)) {
        for (number, name, activity) in [
            (0, "panel", Activity::Waiting),
            (2, "console\x1b[2J", Activity::Running),
            (11, "idle", Activity::Ready),
        ] {
            each(
                number,
                Thread {
                    name,
                    priority: number as u8 + 1,
                    activity,
                    stack_used: 984,
                    stack_size: 4096,
                    #[cfg(feature = "times")]
                    ran: 0,
                },
            );
        }
    }

    fn crash(&mut self, _: u32) -> Option<Record> {
        None
    }

    fn set_priority(&mut self, _: u8, _: u8) -> Result<&'static str, NotChanged> {
        panic!("looking changed a priority")
    }

    fn stop(&mut self) {
        panic!("looking stopped the device")
    }

    fn restart(&mut self) {
        panic!("looking restarted the device")
    }
}

impl Facts for Chip {
    fn layout(&mut self) -> &'static str {
        "micro"
    }

    fn slot(&mut self) -> Option<char> {
        self.slot
    }

    fn reset(&mut self) -> &'static str {
        "power or the reset pin"
    }
}

fn run(how: Look, chip: &mut Chip, path: &str) -> Result<(bool, String), Error> {
    let mut out = String::new();
    look(how, &TREE, chip, path, &mut out).map(|done| (done, out))
}

fn shows(how: Look, path: &str) -> String {
    let (done, out) = run(how, &mut chip(), path).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    assert!(done, "{path}");
    out
}

/// What a built-in command prints in a terminal.
fn built_in(line: &str) -> String {
    let mut sent = Vec::new();
    let mut shell = Shell::new("lamp", const { &Commands::new(&[]) });
    for byte in format!("\r{line}\r").bytes() {
        let input = auris_link::Input::Text(byte);
        shell.take(&input, &(), &mut chip(), &mut |bytes| {
            sent.extend_from_slice(bytes)
        });
    }
    String::from_utf8(sent).unwrap()
}

#[test]
fn values_are_those_of_the_commands() {
    assert_eq!(shows(Cat, "/sys/uptime"), "1 h 2 min 3 s\n");
    assert!(built_in("uptime").contains("1 h 2 min 3 s\r\n"));
    let (version, state) = (shows(Cat, "/sys/version"), shows(Cat, "/boot/state"));
    assert!(built_in("version").contains(&format!(
        "lamp {}, {}\r\n",
        version.trim(),
        state.trim()
    )));
    let threads = built_in("threads");
    for number in ["0", "2", "11"] {
        let value = |name| {
            shows(Cat, &format!("/proc/{number}/{name}"))
                .trim()
                .to_owned()
        };
        let row = threads
            .lines()
            .find(|row| row.trim_start().starts_with(&format!("{number} ")))
            .unwrap();
        for name in ["priority", "state", "stack"] {
            assert!(row.contains(&value(name)), "{name} in {row:?}");
        }
    }
    assert_eq!(shows(Cat, "/proc/0/name"), "panel\n");
    assert_eq!(shows(Cat, "/proc/0/stack"), "984 of 4,096\n");
    assert_eq!(shows(Cat, "/boot/layout"), "micro\n");
    assert_eq!(shows(Cat, "/boot/slot"), "b\n");
    assert_eq!(shows(Cat, "/sys/reset"), "power or the reset pin\n");
}

#[test]
fn what_the_device_does_not_know_is_not_guessed() {
    let mut chip = Chip {
        version: None,
        slot: None,
    };
    for path in ["/boot/slot", "/boot/state", "/sys/version"] {
        assert_eq!(
            run(Cat, &mut chip, path).unwrap().1,
            "not known\n",
            "{path}"
        );
    }
    chip.version = Some(([1, 0, 0], State::Unknown));
    assert_eq!(run(Cat, &mut chip, "/boot/state").unwrap().1, "not known\n");
    chip.version = Some(([1, 0, 0], State::OnTrial));
    assert_eq!(run(Cat, &mut chip, "/boot/state").unwrap().1, "on trial\n");
}

#[test]
fn a_thread_cannot_steer_the_terminal() {
    assert_eq!(shows(Cat, "/proc/2/name"), "console [2J\n");
}

/// The page promises that nothing else is there.
#[test]
fn every_name_is_on_the_page_and_every_name_of_the_page_is_there() {
    let page = include_str!("../../../docs/names.md");
    let (mut open, mut seen) = (vec![String::new()], Vec::new());
    while let Some(folder) = open.pop() {
        for row in shows(Ls, if folder.is_empty() { "/" } else { &folder }).lines() {
            let (kind, name) = row.trim_start().split_once(' ').unwrap();
            let path = format!("{folder}/{name}");
            match kind {
                "value" => {
                    shows(Cat, &path);
                    assert_eq!(shows(Stat, &path), "value\n");
                    let name = name.to_owned();
                    seen.push(match folder.as_str() {
                        "/dev/light" => format!("/dev/<device>/{name}"),
                        _ if folder.starts_with("/proc/") => format!("/proc/<number>/{name}"),
                        _ => path,
                    });
                }
                "folder" if folder == "/mnt" => seen.push("/mnt/<volume>/...".to_owned()),
                "folder" => {
                    assert_eq!(shows(Stat, &path), "folder\n");
                    open.push(path);
                }
                "link" => {
                    // The same folder as by the name of the device.
                    assert_eq!(shows(Ls, &path), shows(Ls, "/dev/light"));
                    assert_eq!(shows(Stat, &path), "folder\n");
                    seen.push("/dev/gpio/<number>".to_owned());
                }
                other => panic!("{other}"),
            }
        }
    }
    seen.sort();
    seen.dedup();
    let names = page
        .split("## The names")
        .nth(1)
        .unwrap()
        .split("\n## ")
        .next()
        .unwrap();
    let mut promised: Vec<_> = names
        .lines()
        .filter_map(|row| row.strip_prefix("| `/")?.split_once('`'))
        .map(|(name, _)| format!("/{name}"))
        .collect();
    promised.sort();
    assert_eq!(seen, promised);
}

#[test]
fn files_are_left_to_the_volume() {
    for how in [Ls, Cat, Stat] {
        for path in ["/mnt/data", "/mnt/data/a.txt"] {
            assert_eq!(
                run(how, &mut chip(), path).unwrap(),
                (false, String::new()),
                "{path}"
            );
        }
    }
    assert_eq!(shows(Ls, "/mnt"), "  folder data\n");
}

#[test]
fn a_wrong_path_says_what_is_wrong() {
    let fails = |how, path, with: &str| {
        let error = run(how, &mut chip(), path).unwrap_err();
        assert!(format!("{error:?}").contains(with), "{path}: {error:?}");
    };
    for path in ["", "sys", "/sys/", "/sys/../boot", "//"] {
        fails(Cat, path, "a path is like");
    }
    for path in [
        "/keys",
        "/settings",
        "/sys/key",
        "/proc/1/name",
        "/proc/12",
        "/apps",
        "/mnt/other",
        "/boot/slot/x",
    ] {
        fails(Cat, path, "nothing has this name");
    }
    fails(Cat, "/sys", "this is a folder");
    fails(Ls, "/sys/uptime", "this is no folder");
}
