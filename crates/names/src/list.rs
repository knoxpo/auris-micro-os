//! What is in a folder, in pages.

use core::fmt;

use crate::{Error, Found, Node, Source, find::What};

/// The name of an entry in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    Text(&'static str),
    Number(u16),
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Text(text) => f.write_str(text),
            Self::Number(number) => number.fmt(f),
        }
    }
}

/// One entry of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: Name,
    /// Where a second name leads to has to be looked up, so this is [`Kind::Same`] for one.
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Value,
    /// A second name of another entry.
    Same,
    Outside,
}

/// How far a list has come. It starts with [`Position::default`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position(u32);

impl<K: Copy> Found<'_, K> {
    /// Puts the next entries into `items` and says how many. Fewer than there is room for means that there are no
    /// more. Call it again with the same `position` for the next ones.
    ///
    /// Things with numbers can come and go between two calls. No number comes twice, and none that is there all the
    /// time is left out.
    pub fn list(
        &self,
        source: &mut dyn Source<K>,
        position: &mut Position,
        items: &mut [Item],
    ) -> Result<usize, Error> {
        let mut count = 0;
        for room in items {
            let item = match self.what {
                What::Folder(entries) => entries.get(position.0 as usize).map(|entry| Item {
                    name: Name::Text(entry.name),
                    kind: match entry.node {
                        Node::Folder(_) | Node::Numbered(..) => Kind::Folder,
                        Node::Value(_) => Kind::Value,
                        Node::Same(_) => Kind::Same,
                        Node::Outside(_) => Kind::Outside,
                    },
                }),
                What::Numbers(key, _) => {
                    let next = u16::try_from(position.0).ok();
                    let next = next.and_then(|from| source.next(key, from));
                    next.map(|number| {
                        position.0 = number.into();
                        Item {
                            name: Name::Number(number),
                            kind: Kind::Folder,
                        }
                    })
                }
                What::Value(_) => return Err(Error::Value),
                What::Outside(_) => return Err(Error::Outside),
            };
            let Some(item) = item else { break };
            *room = item;
            position.0 += 1;
            count += 1;
        }
        Ok(count)
    }
}
