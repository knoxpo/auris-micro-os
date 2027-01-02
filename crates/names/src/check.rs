//! Checks the table while the program is built.

use crate::{Entry, MAX_DEPTH, MAX_ENTRIES, MAX_NAME, Node};

/// `depth` is that of the entries, from 1 on.
pub const fn folder<K>(root: &[Entry<K>], entries: &[Entry<K>], depth: usize, numbered: bool) {
    assert!(
        entries.len() <= MAX_ENTRIES,
        "a folder has too many entries"
    );
    assert!(
        entries.is_empty() || depth <= MAX_DEPTH,
        "an entry is too deep in the tree"
    );
    let mut i = 0;
    while i < entries.len() {
        let name = entries[i].name.as_bytes();
        assert!(
            is_name(name),
            "a name is empty, too long, or has a character that it cannot have"
        );
        let mut other = 0;
        while other < i {
            assert!(
                !same(name, entries[other].name.as_bytes()),
                "a folder has a name twice"
            );
            other += 1;
        }
        match &entries[i].node {
            Node::Folder(inner) => folder(root, inner, depth + 1, numbered),
            Node::Numbered(_, inner) => {
                // An `Id` has room for one number.
                assert!(!numbered, "a folder with numbers is inside of another one");
                assert!(depth < MAX_DEPTH, "an entry is too deep in the tree");
                folder(root, inner, depth + 2, true);
            }
            Node::Same(path) => assert!(
                leads_to_entry(root, path.as_bytes()),
                "a second name does not lead to another entry"
            ),
            Node::Value(_) | Node::Outside(_) => {}
        }
        i += 1;
    }
}

/// Visible ASCII without `/`, and not `.` or `..`.
const fn is_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > MAX_NAME || same(name, b".") || same(name, b"..") {
        return false;
    }
    let mut i = 0;
    while i < name.len() {
        if !name[i].is_ascii_graphic() || name[i] == b'/' {
            return false;
        }
        i += 1;
    }
    true
}

/// Only through folders of the table, and not to another second name.
const fn leads_to_entry<K>(mut entries: &[Entry<K>], path: &[u8]) -> bool {
    let mut rest = path;
    loop {
        let [b'/', behind @ ..] = rest else {
            return false;
        };
        let mut end = 0;
        while end < behind.len() && behind[end] != b'/' {
            end += 1;
        }
        let (name, next) = behind.split_at(end);
        let mut i = 0;
        while i < entries.len() && !same(name, entries[i].name.as_bytes()) {
            i += 1;
        }
        if i == entries.len() {
            return false;
        }
        match &entries[i].node {
            Node::Same(_) => return false,
            _ if next.is_empty() => return true,
            Node::Folder(inner) => entries = inner,
            _ => return false,
        }
        rest = next;
    }
}

const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}
