//! What `ls`, `cat` and `stat` show of the [tree of names](auris_names), from what the built-in commands ask too.
//! `docs/names.md` has all names.

use core::fmt::{self, Write};

use auris_names::{Entry, Item, Kind, Name, Node, Position, Source, Tree};

use crate::{
    commands::{Bytes, Device, Thread},
    message::State,
    program::{Error, Result as Done},
    sleep::{time, visible},
};

/// What the tree shows, and no command does.
pub trait Facts: Device {
    /// The name of the flash layout.
    fn layout(&mut self) -> &'static str;
    /// The slot that the program was started from. None if the chip does not say it.
    fn slot(&mut self) -> Option<char>;
    /// Why the chip started.
    fn reset(&mut self) -> &'static str;
}

/// What is behind a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Activity,
    /// A volume. Its files are not in the tree, and the commands for files show them.
    Files,
    Layout,
    Name,
    Priority,
    Reset,
    Slot,
    Stack,
    State,
    /// What was known when the program was built.
    Text(&'static &'static str),
    Threads,
    Uptime,
    Version,
}

pub const BOOT: Node<Key> = Node::Folder(&[
    Entry::new("layout", Node::Value(Key::Layout)),
    Entry::new("slot", Node::Value(Key::Slot)),
    Entry::new("state", Node::Value(Key::State)),
]);
pub const PROC: Node<Key> = Node::Numbered(
    Key::Threads,
    &[
        Entry::new("name", Node::Value(Key::Name)),
        Entry::new("priority", Node::Value(Key::Priority)),
        Entry::new("stack", Node::Value(Key::Stack)),
        Entry::new("state", Node::Value(Key::Activity)),
    ],
);
pub const SYS: Node<Key> = Node::Folder(&[
    Entry::new("reset", Node::Value(Key::Reset)),
    Entry::new("uptime", Node::Value(Key::Uptime)),
    Entry::new("version", Node::Value(Key::Version)),
]);

struct Values<'a>(&'a mut dyn Facts);

impl Values<'_> {
    /// The thread with the lowest number that is not below `from`.
    fn thread(&mut self, from: u16) -> Option<(u16, Thread)> {
        let mut lowest: Option<(u16, Thread)> = None;
        self.0.threads(&mut |number, thread| {
            // There are never so many that a number does not fit.
            let number = number as u16;
            if number >= from && lowest.as_ref().is_none_or(|(other, _)| number < *other) {
                lowest = Some((number, thread));
            }
        });
        lowest
    }
}

impl Source<Key> for Values<'_> {
    fn read(
        &mut self,
        key: Key,
        number: u16,
        out: &mut dyn Write,
    ) -> Result<(), auris_names::Error> {
        let text = match key {
            Key::Text(text) => text,
            Key::Layout => self.0.layout(),
            Key::Reset => self.0.reset(),
            Key::Slot => match self.0.slot() {
                Some(slot) => return Ok(out.write_char(slot)?),
                None => NOT_KNOWN,
            },
            Key::Uptime => return Ok(time(out, self.0.uptime())?),
            Key::State | Key::Version => match (key, self.0.version()) {
                (Key::Version, Some(([major, minor, patch], _))) => {
                    return Ok(write!(out, "{major}.{minor}.{patch}")?);
                }
                (_, Some((_, State::Confirmed))) => "confirmed",
                (_, Some((_, State::OnTrial))) => "on trial",
                _ => NOT_KNOWN,
            },
            Key::Activity | Key::Name | Key::Priority | Key::Stack => {
                let thread = self.thread(number).filter(|(found, _)| *found == number);
                let (_, thread) = thread.ok_or(auris_names::Error::NotFound)?;
                match key {
                    Key::Name => return Ok(visible(out, thread.name)?),
                    Key::Priority => return Ok(write!(out, "{}", thread.priority)?),
                    Key::Stack => {
                        let (used, size) = (Bytes(thread.stack_used), Bytes(thread.stack_size));
                        return Ok(write!(out, "{used} of {size}")?);
                    }
                    _ => thread.activity.name(),
                }
            }
            Key::Files | Key::Threads => return Err(auris_names::Error::Folder),
        };
        Ok(out.write_str(text)?)
    }

    fn next(&mut self, _: Key, from: u16) -> Option<u16> {
        self.thread(from).map(|(number, _)| number)
    }
}

const NOT_KNOWN: &str = "not known";

/// The three commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Lists a folder.
    Ls,
    /// Shows a value.
    Cat,
    /// Says what has this name.
    Stat,
}

/// Runs one of them. It returns false for what is in a volume, which only the files know.
pub fn look(
    how: Look,
    tree: &Tree<Key>,
    facts: &mut dyn Facts,
    path: &str,
    out: &mut dyn Write,
) -> Result<bool, Error> {
    match show(how, tree, &mut Values(facts), path, out) {
        Ok(()) => Ok(true),
        Err(auris_names::Error::Outside) => Ok(false),
        Err(why) => Err(text(why)),
    }
}

fn show(
    how: Look,
    tree: &Tree<Key>,
    values: &mut Values,
    path: &str,
    out: &mut dyn Write,
) -> Result<(), auris_names::Error> {
    let found = tree.find(values, path)?;
    if found.rest().is_some() {
        return Err(auris_names::Error::Outside);
    }
    match how {
        Look::Cat => found.read(values, out)?,
        Look::Stat => out.write_str(if found.is_folder() { FOLDER } else { VALUE })?,
        Look::Ls => {
            let mut position = Position::default();
            let mut item = [Item {
                name: Name::Number(0),
                kind: Kind::Value,
            }];
            while found.list(values, &mut position, &mut item)? == 1 {
                let [Item { name, kind }] = item;
                let kind = match kind {
                    Kind::Value => VALUE,
                    Kind::Folder | Kind::Outside => FOLDER,
                    Kind::Same => "link",
                };
                writeln!(out, "{kind:>8} {name}")?;
            }
            return Ok(());
        }
    }
    Ok(out.write_str("\n")?)
}

const FOLDER: &str = "folder";
const VALUE: &str = "value";

fn text(why: auris_names::Error) -> Error {
    use auris_names::Error as Why;
    Error(match why {
        Why::BadPath => "a path is like / or /sys/uptime",
        Why::NotFound => "nothing has this name",
        Why::Folder => "this is a folder",
        Why::Value => "this is no folder",
        _ => return fmt::Error.into(),
    })
}

/// For a path that does not start with `/`, in a program without volumes.
pub fn no_files() -> Done {
    Err(text(auris_names::Error::BadPath))
}
