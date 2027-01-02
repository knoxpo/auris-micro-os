//! From a path to an entry.

use core::fmt;

use crate::{Entry, Error, Id, MAX_PATH, Node, Source, Tree};

/// What a path led to.
pub struct Found<'p, K: 'static> {
    pub(crate) id: Id,
    pub(crate) what: What<K>,
    rest: &'p str,
}

pub(crate) enum What<K: 'static> {
    Folder(&'static [Entry<K>]),
    /// The folder that has the things with numbers in it, and the entries that each of them has.
    Numbers(K, &'static [Entry<K>]),
    Value(K),
    Outside(K),
}

// In bytes, because searching in text takes more code, and a program for a small chip has to hold all of it.

impl<K: Copy> Tree<K> {
    /// Looks for an absolute path, such as `/sys/uptime`. `/` is the root, and no other path ends with `/`.
    pub fn find<'p>(
        &self,
        source: &mut dyn Source<K>,
        path: &'p str,
    ) -> Result<Found<'p, K>, Error> {
        check(path.as_bytes())?;
        self.walk(source, path)
    }

    fn walk<'p>(&self, source: &mut dyn Source<K>, path: &'p str) -> Result<Found<'p, K>, Error> {
        let mut found = Found {
            id: Id::ROOT,
            what: What::Folder(self.0),
            rest: "",
        };
        let mut rest = path.as_bytes();
        while let Some(name) = next_name(&mut rest) {
            found.what = match found.what {
                What::Folder(entries) => {
                    let index = (entries.iter()).position(|entry| entry.name.as_bytes() == name);
                    let index = index.ok_or(Error::NotFound)?;
                    found.id = found.id.child(index);
                    match &entries[index].node {
                        Node::Folder(inner) => What::Folder(inner),
                        Node::Value(key) => What::Value(*key),
                        Node::Outside(key) => What::Outside(*key),
                        Node::Numbered(key, inner) => What::Numbers(*key, inner),
                        // `Tree::new` has checked that no second name is on that path, so this goes one step deep.
                        Node::Same(path) => {
                            let first = self.walk(source, path)?;
                            found.id = first.id;
                            first.what
                        }
                    }
                }
                What::Numbers(key, inner) => {
                    let number = number(name).ok_or(Error::NotFound)?;
                    if source.next(key, number) != Some(number) {
                        return Err(Error::NotFound);
                    }
                    // Not the folder itself, which has the number 0 too.
                    found.id = found.id.child(0);
                    found.id.number = number;
                    What::Folder(inner)
                }
                What::Value(_) => return Err(Error::NotFound),
                What::Outside(_) => {
                    let start = path.len() - rest.len() - name.len();
                    found.rest = path.get(start..).unwrap_or_default();
                    break;
                }
            };
        }
        Ok(found)
    }
}

impl<'p, K: Copy> Found<'p, K> {
    /// The same for each name of this entry.
    pub fn id(&self) -> Id {
        self.id
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.what, What::Folder(_) | What::Numbers(..))
    }

    /// For a [`Node::Outside`]: its key, and the path behind it, without a `/` in front. That is empty for the
    /// place itself. Its names were checked for what no path can have, but not looked for.
    pub fn rest(&self) -> Option<(K, &'p str)> {
        match self.what {
            What::Outside(key) => Some((key, self.rest)),
            _ => None,
        }
    }

    /// Writes the value as text.
    pub fn read(&self, source: &mut dyn Source<K>, out: &mut dyn fmt::Write) -> Result<(), Error> {
        match self.what {
            What::Value(key) => source.read(key, self.id.number, out),
            What::Folder(_) | What::Numbers(..) => Err(Error::Folder),
            What::Outside(_) => Err(Error::Outside),
        }
    }
}

/// Takes the `/` and the name behind it. None at the end, and for the root.
fn next_name<'p>(rest: &mut &'p [u8]) -> Option<&'p [u8]> {
    let [_, behind @ ..] = *rest else {
        return None;
    };
    let end = behind.iter().position(|&byte| byte == b'/');
    let name;
    (name, *rest) = behind.split_at(end.unwrap_or(behind.len()));
    (!name.is_empty()).then_some(name)
}

fn check(path: &[u8]) -> Result<(), Error> {
    let starts_right = path.first() == Some(&b'/');
    if !starts_right || path.len() > MAX_PATH || path.iter().any(u8::is_ascii_control) {
        return Err(Error::BadPath);
    }
    let mut rest = path;
    while rest.len() > 1 {
        if matches!(next_name(&mut rest), None | Some(b"." | b"..")) || rest == b"/" {
            return Err(Error::BadPath);
        }
    }
    Ok(())
}

/// Only as a list shows it: no sign, and no 0 in front.
fn number(name: &[u8]) -> Option<u16> {
    if name.len() > 1 && name[0] == b'0' {
        return None;
    }
    let mut number = 0u32;
    for byte in name {
        let digit = byte.wrapping_sub(b'0');
        if digit > 9 || number > u32::from(u16::MAX) {
            return None;
        }
        number = number * 10 + u32::from(digit);
    }
    number.try_into().ok()
}
