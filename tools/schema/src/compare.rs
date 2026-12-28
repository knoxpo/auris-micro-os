//! Whether a changed schema has the version that its changes need.

use std::cmp::Ordering;

use auris_board::Problem;

use crate::schema::{Field, Message, Schema, Type};

/// Compares a schema with the one that was released before. Empty if its version fits.
///
/// A new message, a new field at the end of one, and a new name of an enum, a lease or a reason need a
/// higher minor version. Everything else needs a higher major one.
pub fn compare(released: &Schema, new: &Schema) -> Vec<Problem> {
    let mut found = Found {
        file: new.file.clone(),
        problems: Vec::new(),
        old: released.version,
        new: new.version,
    };
    let [major, minor] = released.version;
    match new.version.cmp(&released.version) {
        Ordering::Less => {
            let text = format!("the version is lower than the released one, {major}.{minor}");
            found.add(None, text);
            return found.problems;
        }
        _ if new.version[0] > major => return Vec::new(),
        _ => {}
    }
    if released.name != new.name {
        found.major(None, format!("the name was {}", released.name));
    }
    for old in &released.enums {
        match new.enums.iter().find(|e| e.name == old.name) {
            Some(now) => found.names(&old.name, now.line, &old.values, &now.values),
            None => found.major(None, format!("the enum {} is gone", old.name)),
        }
    }
    found.names("the leases", None, &released.leases, &new.leases);
    found.names("the reasons", None, &released.reasons, &new.reasons);
    for old in &released.messages {
        let same = |m: &&Message| (m.group, m.kind) == (old.group, old.kind);
        match new.messages.iter().find(same) {
            Some(now) => found.message(released, new, old, now),
            None => found.major(None, format!("{} is gone", old.name)),
        }
    }
    for now in &new.messages {
        let same = |m: &Message| (m.group, m.kind) == (now.group, now.kind);
        if !released.messages.iter().any(same) {
            found.since(&now.name, now.line, now.since);
        }
    }
    found.problems
}

struct Found {
    file: String,
    problems: Vec<Problem>,
    old: [u8; 2],
    new: [u8; 2],
}

impl Found {
    fn add(&mut self, line: Option<usize>, text: String) {
        self.problems.push(Problem {
            file: self.file.clone(),
            line,
            code: None,
            text,
        });
    }

    fn major(&mut self, line: Option<usize>, text: String) {
        let next = self.old[0].saturating_add(1);
        self.add(line, format!("{text}. This needs the version {next}.0"));
    }

    /// Something new has to say with which version it came.
    fn since(&mut self, name: &str, line: Option<usize>, since: u8) {
        let [major, minor] = self.old;
        if self.new[1] <= minor {
            let next = minor.saturating_add(1);
            let text = format!("{name} is new. This needs the version {major}.{next}");
            self.add(line, text);
        } else if since <= minor {
            let text = format!(
                "{name} is new, so it needs `since = {}`. {major}.{minor} is released without it",
                self.new[1]
            );
            self.add(line, text);
        }
    }

    fn names(
        &mut self,
        what: &str,
        line: Option<usize>,
        old: &[(String, u8)],
        new: &[(String, u8)],
    ) {
        for entry in old {
            if !new.contains(entry) {
                let text = format!("{what} had {} = {}", entry.0, entry.1);
                self.major(line, text);
            }
        }
        if new.len() > old.len() && self.new[1] <= self.old[1] {
            let [major, minor] = self.old;
            let next = minor.saturating_add(1);
            let text = format!("{what} got a new name. This needs the version {major}.{next}");
            self.add(line, text);
        }
    }

    fn message(&mut self, released: &Schema, new: &Schema, old: &Message, now: &Message) {
        let name = &now.name;
        let lease = |s: &Schema, m: &Message| m.lease.map(|at| s.leases[at].1);
        for (what, same) in [
            ("name", old.name == *name),
            ("role", old.role == now.role),
            ("lease", lease(released, old) == lease(new, now)),
            ("repeat", old.repeat == now.repeat),
            ("reply", old.reply == now.reply),
            ("since", old.since == now.since),
        ] {
            if !same {
                self.major(now.line, format!("{what} of {} has changed", old.name));
            }
        }
        for (at, field) in old.fields.iter().enumerate() {
            let same = |now: &Field| {
                (&field.name, field.min, field.max, &field.unit)
                    == (&now.name, now.min, now.max, &now.unit)
                    && field.since == now.since
                    && field.default == now.default
                    && type_name(released, &field.kind) == type_name(new, &now.kind)
            };
            if !now.fields.get(at).is_some_and(same) {
                let text = format!("the field {} of {name} is gone or has changed", field.name);
                self.major(now.line, text);
                return;
            }
        }
        for field in &now.fields[old.fields.len()..] {
            let field_name = format!("the field {} of {name}", field.name);
            self.since(&field_name, field.line, field.since);
        }
    }
}

fn type_name(schema: &Schema, kind: &Type) -> String {
    match kind {
        Type::Enum(at) => schema.enums[*at].name.clone(),
        Type::List(item, count) => format!("[{}; {count}]", type_name(schema, item)),
        other => format!("{other:?}"),
    }
}
