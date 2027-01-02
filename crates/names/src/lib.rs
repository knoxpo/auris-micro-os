//! One tree of names for what a device has and does, such as `/sys/uptime`. It is only for looking: nothing is
//! changed through it.
//!
//! The tree is a table in flash, and holds no value. A [`Source`] reads each value when somebody asks. So this
//! package knows no chip, and what the tree shows is never old.
//!
//! ```
//! use auris_names::{Entry, Error, Node, Source, Tree};
//! use core::fmt::Write;
//!
//! #[derive(Clone, Copy)]
//! enum Key { Uptime, Threads, Name }
//!
//! static TREE: Tree<Key> = Tree::new(&[
//!     Entry::new("proc", Node::Numbered(Key::Threads, &[Entry::new("name", Node::Value(Key::Name))])),
//!     Entry::new("sys", Node::Folder(&[Entry::new("uptime", Node::Value(Key::Uptime))])),
//! ]);
//!
//! struct Device;
//! impl Source<Key> for Device {
//!     fn read(&mut self, key: Key, number: u16, out: &mut dyn Write) -> Result<(), Error> {
//!         match key {
//!             Key::Uptime => write!(out, "12 s")?,
//!             Key::Name => write!(out, "{}", ["idle", "main"][number as usize])?,
//!             Key::Threads => return Err(Error::Folder),
//!         }
//!         Ok(())
//!     }
//!     fn next(&mut self, _: Key, from: u16) -> Option<u16> {
//!         (from < 2).then_some(from)
//!     }
//! }
//!
//! let mut text = String::new();
//! TREE.find(&mut Device, "/proc/1/name")?.read(&mut Device, &mut text)?;
//! assert_eq!(text, "main");
//! # Ok::<(), Error>(())
//! ```
#![no_std]
#![forbid(unsafe_code)]

mod check;
mod find;
mod list;

use core::fmt;

pub use find::Found;
pub use list::{Item, Kind, Name, Position};

/// The longest path, in bytes.
pub const MAX_PATH: usize = 120;
/// The longest name in a tree, in bytes. Names of files have the limit of their file system.
pub const MAX_NAME: usize = 64;
/// How many folders and values a path can go through. What is behind [`Node::Outside`] does not count.
pub const MAX_DEPTH: usize = 4;
/// How many entries a folder of the table can have.
pub const MAX_ENTRIES: usize = 255;

/// A name, and what it stands for.
pub struct Entry<K: 'static> {
    name: &'static str,
    node: Node<K>,
}

impl<K> Entry<K> {
    pub const fn new(name: &'static str, node: Node<K>) -> Self {
        Self { name, node }
    }
}

/// What a name stands for. `K` is how the [`Source`] tells its values apart.
pub enum Node<K: 'static> {
    Folder(&'static [Entry<K>]),
    Value(K),
    /// A folder of things with numbers, such as threads. The source says which there are, and each has these
    /// entries.
    Numbered(K, &'static [Entry<K>]),
    /// A second name for the entry with this path. That one cannot be a second name too, so there are no circles.
    Same(&'static str),
    /// Something else knows what is behind it, such as a file system. See [`Found::rest`].
    Outside(K),
}

/// Knows the values.
pub trait Source<K> {
    /// Writes the value as text. `number` is that of the [`Node::Numbered`] on the way to it, otherwise 0.
    /// If the thing with that number has gone, this is [`Error::NotFound`].
    fn read(&mut self, key: K, number: u16, out: &mut dyn fmt::Write) -> Result<(), Error>;

    /// The lowest number of a [`Node::Numbered`] that is there and is not below `from`.
    fn next(&mut self, key: K, from: u16) -> Option<u16>;
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The path does not start with `/`, is too long, or has a name that is empty, `.` or `..`, or has a control
    /// character.
    BadPath,
    /// Nothing has this name.
    NotFound,
    /// This is a folder, and has no value.
    Folder,
    /// This is a value, and has nothing in it.
    Value,
    /// The tree does not know what is here. See [`Found::rest`].
    Outside,
    /// The text did not fit, or could not be sent.
    Output,
}

impl From<fmt::Error> for Error {
    fn from(_: fmt::Error) -> Self {
        Self::Output
    }
}

/// Tells one entry from all others, whichever name led to it. It holds for one build of the program: another one
/// may have another tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id {
    /// The place in each folder on the way, from 1 on, with 8 bits for each.
    places: u32,
    number: u16,
}

const _: () = assert!(MAX_DEPTH * 8 <= u32::BITS as usize && MAX_ENTRIES <= u8::MAX as usize);

impl Id {
    const ROOT: Self = Self {
        places: 0,
        number: 0,
    };

    const fn child(self, index: usize) -> Self {
        Self {
            places: self.places << 8 | (index as u32 + 1),
            number: self.number,
        }
    }
}

/// All names. Belongs in a static.
pub struct Tree<K: 'static>(&'static [Entry<K>]);

impl<K> Tree<K> {
    /// # Panics
    /// If a name is twice in a folder or cannot be in a path, if something is too deep or a folder too large, or if
    /// a [`Node::Same`] does not lead to another entry. In a static, that is an error of the compiler:
    ///
    /// ```compile_fail,E0080
    /// use auris_names::{Entry, Node, Tree};
    /// static TWICE: Tree<()> = Tree::new(&[
    ///     Entry::new("a", Node::Value(())),
    ///     Entry::new("a", Node::Value(())),
    /// ]);
    /// ```
    pub const fn new(root: &'static [Entry<K>]) -> Self {
        check::folder(root, root, 1, false);
        Self(root)
    }
}
