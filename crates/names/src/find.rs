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
    /// The folder that has the things with numbers in it.
    Numbers(K),
    Value(K),
    Outside(K),
}

impl<K: Copy> Tree<K> {
    /// Looks for an absolute path, such as `/sys/uptime`. `/` is the root, and no other path ends with `/`.
    pub fn find<'p>(
        &self,
        source: &mut dyn Source<K>,
        path: &'p str,
    ) -> Result<Found<'p, K>, Error> {
        let mut rest = check(path)?;
        let mut found = Found {
            id: Id::ROOT,
            what: What::Folder(self.0),
            rest: "",
        };
        // The entries of each thing in the folder with numbers that was found last.
        let mut of_each: &'static [Entry<K>] = &[];
        while !rest.is_empty() {
            let (name, behind) = rest.split_once('/').unwrap_or((rest, ""));
            match found.what {
                What::Folder(entries) => {
                    (found.id, found.what) = self.step(found.id, entries, name, &mut of_each)?;
                }
                What::Numbers(key) => {
                    let number = number(name).ok_or(Error::NotFound)?;
                    if source.next(key, number) != Some(number) {
                        return Err(Error::NotFound);
                    }
                    // Not the folder itself, which has the number 0 too.
                    found.id = found.id.child(0);
                    found.id.number = number;
                    found.what = What::Folder(of_each);
                }
                What::Value(_) => return Err(Error::NotFound),
                What::Outside(_) => {
                    found.rest = rest;
                    break;
                }
            }
            rest = behind;
        }
        Ok(found)
    }

    /// Goes to the entry with this name, and from a second name to the first one.
    fn step(
        &self,
        id: Id,
        entries: &'static [Entry<K>],
        name: &str,
        of_each: &mut &'static [Entry<K>],
    ) -> Result<(Id, What<K>), Error> {
        let index = entries.iter().position(|entry| entry.name == name);
        let index = index.ok_or(Error::NotFound)?;
        let id = id.child(index);
        let what = match &entries[index].node {
            Node::Folder(inner) => What::Folder(inner),
            Node::Value(key) => What::Value(*key),
            Node::Outside(key) => What::Outside(*key),
            Node::Numbered(key, inner) => {
                *of_each = inner;
                What::Numbers(*key)
            }
            Node::Same(path) => return self.first(path, of_each),
        };
        Ok((id, what))
    }

    /// The entry of a second name. [`Tree::new`] has checked that it is there and is no second name.
    fn first(
        &self,
        path: &'static str,
        of_each: &mut &'static [Entry<K>],
    ) -> Result<(Id, What<K>), Error> {
        let mut at = (Id::ROOT, What::Folder(self.0));
        for name in path.split('/').skip(1) {
            let What::Folder(entries) = at.1 else {
                return Err(Error::NotFound);
            };
            at = self.step(at.0, entries, name, of_each)?;
        }
        Ok(at)
    }
}

impl<'p, K: Copy> Found<'p, K> {
    /// The same for each name of this entry.
    pub fn id(&self) -> Id {
        self.id
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.what, What::Folder(_) | What::Numbers(_))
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
            What::Folder(_) | What::Numbers(_) => Err(Error::Folder),
            What::Outside(_) => Err(Error::Outside),
        }
    }
}

/// Returns what is behind the first `/`.
fn check(path: &str) -> Result<&str, Error> {
    let names = path.strip_prefix('/').ok_or(Error::BadPath)?;
    let wrong = |name: &str| matches!(name, "" | "." | "..");
    if path.len() > MAX_PATH
        || path.bytes().any(|byte| byte.is_ascii_control())
        || !names.is_empty() && names.split('/').any(wrong)
    {
        return Err(Error::BadPath);
    }
    Ok(names)
}

/// Only as a list shows it: no sign, and no 0 in front.
fn number(name: &str) -> Option<u16> {
    let is_exact = name == "0" || !name.starts_with(['0', '+']);
    name.parse().ok().filter(|_| is_exact)
}
