//! A tree like that of a device, with pretended values.

use core::fmt::Write;

use auris_names::{Entry, Error, Found, Item, Kind, MAX_PATH, Name, Node, Position, Source, Tree};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Uptime,
    Threads,
    ThreadName,
    Driver(&'static str),
    Pins,
    Data,
}

const LIGHT: Node<Key> = Node::Folder(&[
    Entry::new("driver", Node::Value(Key::Driver("auris-gpio-led"))),
    Entry::new("pins", Node::Value(Key::Pins)),
]);

static TREE: Tree<Key> = Tree::new(&[
    Entry::new(
        "dev",
        Node::Folder(&[
            Entry::new(
                "gpio",
                Node::Folder(&[Entry::new("23", Node::Same("/dev/light"))]),
            ),
            Entry::new("light", LIGHT),
            // The same content, but another device.
            Entry::new("other", LIGHT),
        ]),
    ),
    Entry::new(
        "mnt",
        Node::Folder(&[Entry::new("data", Node::Outside(Key::Data))]),
    ),
    Entry::new(
        "proc",
        Node::Numbered(
            Key::Threads,
            &[Entry::new("name", Node::Value(Key::ThreadName))],
        ),
    ),
    Entry::new(
        "sys",
        Node::Folder(&[Entry::new("uptime", Node::Value(Key::Uptime))]),
    ),
]);

/// Has these threads.
struct Device(Vec<u16>);

impl Source<Key> for Device {
    fn read(&mut self, key: Key, number: u16, out: &mut dyn Write) -> Result<(), Error> {
        match key {
            Key::Uptime => write!(out, "12 s")?,
            Key::ThreadName if self.0.contains(&number) => write!(out, "thread {number}")?,
            Key::ThreadName => return Err(Error::NotFound),
            Key::Driver(name) => out.write_str(name)?,
            Key::Pins => out.write_str("output 23")?,
            Key::Threads | Key::Data => unreachable!("no value"),
        }
        Ok(())
    }

    fn next(&mut self, key: Key, from: u16) -> Option<u16> {
        assert_eq!(key, Key::Threads);
        self.0
            .iter()
            .copied()
            .filter(|&number| number >= from)
            .min()
    }
}

fn device() -> Device {
    Device(vec![0, 3, u16::MAX])
}

fn find(path: &str) -> Result<Found<'_, Key>, Error> {
    TREE.find(&mut device(), path)
}

fn read(path: &str) -> Result<String, Error> {
    let mut text = String::new();
    find(path)?.read(&mut device(), &mut text)?;
    Ok(text)
}

/// Everything in a folder, with a buffer for so many.
fn list(path: &str, room: usize) -> Vec<Item> {
    let (found, mut position) = (find(path).unwrap(), Position::default());
    let mut all = Vec::new();
    let empty = Item {
        name: Name::Number(0),
        kind: Kind::Value,
    };
    loop {
        let mut items = vec![empty; room];
        let count = found
            .list(&mut device(), &mut position, &mut items)
            .unwrap();
        all.extend(&items[..count]);
        if count < room {
            return all;
        }
    }
}

fn names(path: &str, room: usize) -> Vec<String> {
    list(path, room)
        .iter()
        .map(|item| item.name.to_string())
        .collect()
}

#[test]
fn a_path_leads_to_a_value() {
    assert_eq!(read("/sys/uptime").unwrap(), "12 s");
    assert_eq!(read("/proc/3/name").unwrap(), "thread 3");
    assert_eq!(read("/proc/65535/name").unwrap(), "thread 65535");
    assert_eq!(read("/dev/light/driver").unwrap(), "auris-gpio-led");
}

#[test]
fn a_path_that_is_not_exact_is_refused() {
    let long = format!("/{}", "a".repeat(MAX_PATH));
    for path in [
        "",
        "sys",
        "sys/uptime",
        " /sys",
        "//",
        "//sys",
        "/sys/",
        "/sys//uptime",
        "/.",
        "/..",
        "/../sys",
        "/sys/.",
        "/sys/..",
        "/sys/../sys/uptime",
        "/sys/up\0time",
        "/sys/uptime\n",
        "/mnt/data/../x",
        "/mnt/data//x",
        &long,
    ] {
        assert_eq!(find(path).err(), Some(Error::BadPath), "{path:?}");
    }
    // The longest one is only not there.
    assert_eq!(find(&long[..MAX_PATH]).err(), Some(Error::NotFound));
}

#[test]
fn what_is_not_there_is_not_found() {
    for path in [
        "/nothing",
        "/sy",
        "/syss",
        "/SYS",
        "/sys/uptime/x",
        "/sys/uptime/x/y/z/a/b",
        "/sys/ü",
        "/proc/1",
        "/proc/03",
        "/proc/+3",
        "/proc/-3",
        "/proc/65536",
        "/proc/",
        "/proc/x",
        "/proc/3/stack",
        "/dev/gpio/2",
        "/dev/gpio/023",
        "/dev/gpio/23/driver/x",
    ] {
        let wanted = if path == "/proc/" {
            Error::BadPath
        } else {
            Error::NotFound
        };
        assert_eq!(find(path).err(), Some(wanted), "{path:?}");
    }
}

#[test]
fn both_names_lead_to_one_entry() {
    let same = |a, b| find(a).unwrap().id() == find(b).unwrap().id();
    assert!(same("/dev/light", "/dev/gpio/23"));
    assert!(same("/dev/light/pins", "/dev/gpio/23/pins"));
    assert_eq!(read("/dev/gpio/23/driver"), read("/dev/light/driver"));
    assert!(!same("/dev/light", "/dev/other"));
    assert!(!same("/dev/gpio", "/dev/gpio/23"));
}

/// Walks through everything, also through second names.
#[test]
fn each_entry_has_an_id_of_its_own() {
    let (mut open, mut seen) = (
        vec![String::new()],
        vec![("/".to_owned(), find("/").unwrap().id())],
    );
    while let Some(folder) = open.pop() {
        for item in list(if folder.is_empty() { "/" } else { &folder }, 2) {
            let path = format!("{folder}/{}", item.name);
            let found = find(&path).unwrap();
            assert_eq!(
                found.is_folder(),
                item.kind == Kind::Folder || item.kind == Kind::Same,
                "{path}"
            );
            if item.kind != Kind::Same {
                assert!(
                    seen.iter().all(|(_, id)| *id != found.id()),
                    "{path} {seen:?}"
                );
                seen.push((path.clone(), found.id()));
            }
            if item.kind == Kind::Folder {
                open.push(path);
            }
        }
    }
    // The root, 4 folders in it, 7 under /dev, 1 under /mnt, 6 under /proc and 1 under /sys.
    assert_eq!(seen.len(), 20, "{seen:#?}");
}

#[test]
fn a_list_is_complete_with_every_size_of_the_buffer() {
    for room in 1..6 {
        assert_eq!(names("/", room), ["dev", "mnt", "proc", "sys"], "{room}");
        assert_eq!(names("/proc", room), ["0", "3", "65535"], "{room}");
        assert_eq!(names("/dev/gpio/23", room), ["driver", "pins"], "{room}");
    }
    // No room is no progress, and no end.
    let mut position = Position::default();
    assert_eq!(
        find("/")
            .unwrap()
            .list(&mut device(), &mut position, &mut []),
        Ok(0)
    );
    assert_eq!(position, Position::default());
}

#[test]
fn threads_that_come_and_go_neither_double_nor_hide_others() {
    let found = find("/proc").unwrap();
    let (mut position, mut item) = (Position::default(), [list("/", 1)[0]]);
    let mut next = |threads: &[u16]| {
        let count = found
            .list(&mut Device(threads.to_vec()), &mut position, &mut item)
            .unwrap();
        (count == 1).then(|| item[0].name.to_string())
    };
    assert_eq!(next(&[1, 2, 5]).as_deref(), Some("1"));
    assert_eq!(next(&[0, 1, 5]).as_deref(), Some("5"));
    assert_eq!(next(&[0, 1, 2, 5]), None);
}

#[test]
fn a_thread_that_ended_has_no_value() {
    let name = find("/proc/3/name").unwrap();
    assert_eq!(
        name.read(&mut Device(vec![0]), &mut String::new()),
        Err(Error::NotFound)
    );
}

#[test]
fn a_folder_has_no_value_and_a_value_no_list() {
    assert_eq!(read("/"), Err(Error::Folder));
    assert_eq!(read("/proc"), Err(Error::Folder));
    assert_eq!(read("/proc/3"), Err(Error::Folder));
    let mut items = [list("/", 1)[0]];
    let list = |path: &str, items: &mut [Item]| {
        find(path)
            .unwrap()
            .list(&mut device(), &mut Position::default(), items)
    };
    assert_eq!(list("/sys/uptime", &mut items), Err(Error::Value));
    assert_eq!(list("/mnt/data", &mut items), Err(Error::Outside));
}

#[test]
fn files_are_left_to_their_file_system() {
    for (path, rest) in [
        ("/mnt/data", ""),
        ("/mnt/data/a.txt", "a.txt"),
        ("/mnt/data/a/b/c/d/ü.txt", "a/b/c/d/ü.txt"),
    ] {
        let found = find(path).unwrap();
        assert_eq!(found.rest(), Some((Key::Data, rest)), "{path}");
        assert!(!found.is_folder());
        assert_eq!(read(path), Err(Error::Outside));
    }
    assert_eq!(find("/mnt").unwrap().rest(), None);
}

#[test]
fn text_that_does_not_fit_is_an_error() {
    struct Full;
    impl Write for Full {
        fn write_str(&mut self, _: &str) -> core::fmt::Result {
            Err(core::fmt::Error)
        }
    }
    assert_eq!(
        find("/sys/uptime").unwrap().read(&mut device(), &mut Full),
        Err(Error::Output)
    );
}

/// What [`Tree::new`] refuses. In a static, each of these is an error of the compiler.
#[test]
fn a_wrong_table_is_refused() {
    const V: Node<()> = Node::Value(());
    const DEEP: Node<()> = Node::Folder(&[Entry::new(
        "b",
        Node::Folder(&[Entry::new(
            "c",
            Node::Folder(&[Entry::new("d", Node::Folder(&[Entry::new("e", V)]))]),
        )]),
    )]);
    const IN_NUMBERS: Node<()> = Node::Numbered((), &[Entry::new("x", Node::Numbered((), &[]))]);
    fn refused(root: &'static [Entry<()>]) -> String {
        let error = std::panic::catch_unwind(|| Tree::new(root))
            .err()
            .expect("it was accepted");
        error.downcast_ref::<&str>().unwrap().to_string()
    }
    macro_rules! table {
        ($($name:expr => $node:expr),*) => {{
            static ROOT: &[Entry<()>] = &[$(Entry::new($name, $node)),*];
            ROOT
        }};
    }
    for root in [
        table!("" => V),
        table!("." => V),
        table!(".." => V),
        table!("a/b" => V),
        table!("a b" => V),
        table!("ü" => V),
        table!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" => V),
    ] {
        assert!(refused(root).contains("a name is"));
    }
    assert!(refused(table!("a" => V, "b" => V, "a" => V)).contains("twice"));
    assert!(refused(table!("a" => DEEP)).contains("too deep"));
    assert!(refused(table!("a" => IN_NUMBERS)).contains("inside of another"));
    for root in [
        table!("a" => Node::Same("/a")),
        table!("a" => Node::Same("/b"), "b" => Node::Same("/a")),
        table!("a" => Node::Same("/")),
        table!("a" => Node::Same("b"), "b" => V),
        table!("a" => Node::Same("/c"), "b" => V),
        table!("a" => Node::Same("/b/c"), "b" => V),
        table!("a" => Node::Same("/b/"), "b" => V),
    ] {
        assert!(refused(root).contains("second name"));
    }
    // And right ones are not.
    Tree::new(table!("a" => Node::Same("/b"), "b" => V));
    Tree::new(table!());
}
