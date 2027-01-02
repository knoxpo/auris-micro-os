//! The schema as a file, and its checks.

use std::collections::HashSet;

use auris_board::toml::{File, Section};
use auris_board::{KEYWORDS, Problem};
use auris_protocol::{HEADER, limits};

use crate::{lower, upper};

pub struct Schema {
    pub file: String,
    /// The schema of Auris itself, and not that of a product.
    pub auris: bool,
    pub name: String,
    pub version: [u8; 2],
    pub enums: Vec<Enum>,
    /// Reasons of the product, from 128 up.
    pub reasons: Vec<(String, u8)>,
    pub leases: Vec<(String, u8)>,
    pub messages: Vec<Message>,
}

pub struct Enum {
    pub name: String,
    pub values: Vec<(String, u8)>,
    pub line: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// From the phone.
    Request,
    Reply,
    State,
    Telemetry,
}

pub struct Message {
    pub group: u8,
    pub kind: u8,
    pub name: String,
    pub class: Class,
    /// For requests: `none`, `user` or `owner`.
    pub role: Option<&'static str>,
    /// Index in the list of leases.
    pub lease: Option<usize>,
    pub repeat: bool,
    /// For requests: the name of the message that answers.
    pub reply: Option<String>,
    /// Never shown in a log.
    pub secret: bool,
    pub since: u8,
    pub fields: Vec<Field>,
    pub line: Option<usize>,
}

pub struct Field {
    pub name: String,
    pub kind: Type,
    /// Limits of a number, or of the length of a text in bytes.
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub unit: Option<String>,
    pub since: u8,
    pub default: Option<Value>,
    pub line: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    Number {
        signed: bool,
        bytes: u8,
    },
    /// Index in the list of enums.
    Enum(usize),
    Text,
    Bytes,
    List(Box<Type>, usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Number(i64),
    /// The number of the value.
    Enum(u8),
    Text(String),
    Bytes(Vec<u8>),
    List(Vec<Value>),
}

/// Names of messages and enums that the generated code or its languages use themselves.
#[rustfmt::skip]
const TAKEN: &[&str] = &[
    // Both
    "Command", "Request", "Reason", "Message", "Reader", "Writer", "Object",
    // Rust
    "Self", "Option", "Result", "Some", "None", "Ok", "Err", "Changed", "Reading", "Header",
    "VERSION", "NUMBER", "State", "Records", "Readings",
    // Dart
    "Bool", "DateTime", "Duration", "Enum", "Error", "Exception", "Function", "Future", "Iterable",
    "Iterator", "List", "Map", "Never", "Null", "Pattern", "Record", "Set", "Stream", "String",
    "Symbol", "Type", "Uri", "Client", "ProtocolException", "NoAnswer", "RequestRefused", "Frames",
    "Joiner", "Session", "StateRecord", "SyncedState", "Uint8List", "ByteData", "Override", "Read", "StateError",
];

/// The same for fields and values, as written in Dart.
#[rustfmt::skip]
const TAKEN_LOWER: &[&str] = &[
    "assert", "case", "catch", "class", "default", "extends", "finally", "is", "new", "null",
    "rethrow", "switch", "this", "throw", "var", "void", "with", "hashCode", "runtimeType",
    "toString", "noSuchMethod", "messageGroup", "messageKind", "writeTo", "toBytes", "value",
    "known", "values", "read", "override", "required", "bool", "int", "groupId", "kindId",
    "messageReply", "mayRepeat", "isKept", "check",
];

fn camel(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn snake(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(allowed)
        && !name.ends_with('_')
        && !name.contains("__")
}

fn wrong<T>(section: &Section, key: &str, text: impl Into<String>) -> Result<T, Problem> {
    Err(section.problem(key, None, text.into()))
}

/// A name for a message or an enum.
fn type_name(section: &Section) -> Result<String, Problem> {
    let name = section.text("name")?;
    if !camel(name) {
        return wrong(
            section,
            "name",
            format!("write {name:?} like SetLight, with letters and digits only"),
        );
    }
    if TAKEN.contains(&name) {
        return used(section, name);
    }
    Ok(name.into())
}

fn used<T>(section: &Section, name: &str) -> Result<T, Problem> {
    let text = format!("the generated code uses the name {name} itself. Choose another one");
    wrong(section, "name", text)
}

/// The app calls a request like a function, so `New` could not be one.
fn request_name(section: &Section, name: &str) -> Result<(), Problem> {
    let call = lower(name);
    if KEYWORDS.contains(&call.as_str()) || TAKEN_LOWER.contains(&call.as_str()) {
        let text = format!("Rust or Dart use the name {call} themselves. Choose another one");
        return wrong(section, "name", text);
    }
    Ok(())
}

/// Checks a name of a field or a value. `key` is where the problem is.
fn small_name(section: &Section, key: &str, name: &str) -> Result<(), Problem> {
    if !snake(name) {
        let text = format!("write {name:?} like fade_ms, with small letters, digits and _");
        return wrong(section, key, text);
    }
    if KEYWORDS.contains(&name) || TAKEN_LOWER.contains(&lower(name).as_str()) {
        let text = format!("Rust or Dart use the name {name} themselves. Choose another one");
        return wrong(section, key, text);
    }
    Ok(())
}

/// Names with their numbers, such as `{ off = 0, on = 1 }`.
fn numbered(section: &Section, key: &str, least: u32) -> Result<Vec<(String, u8)>, Problem> {
    let table = section.table(key)?;
    let mut values: Vec<(String, u8)> = Vec::new();
    for name in table.keys() {
        small_name(&table, name, name)?;
        let number = table.number(name, least..=255)? as u8;
        if let Some((other, _)) = values
            .iter()
            .find(|(other, n)| *n == number || upper(other) == upper(name))
        {
            let text = format!("{other} and {name} have the same number or name");
            return wrong(&table, name, text);
        }
        values.push((name.into(), number));
    }
    if values.is_empty() {
        return wrong(section, key, format!("{key} has to name at least one"));
    }
    Ok(values)
}

fn minor(section: &Section, version: [u8; 2]) -> Result<u8, Problem> {
    if !section.has("since") {
        return Ok(0);
    }
    let since = section.number("since", 0..=255)? as u8;
    if since > version[1] {
        let text = format!(
            "since = {since} is newer than the version {}.{} of this file",
            version[0], version[1]
        );
        return wrong(section, "since", text);
    }
    Ok(since)
}

/// Checks a schema of a product.
pub fn read(file: &str, text: &str) -> Result<Schema, Problem> {
    check(file, text, false)
}

/// Checks the schema of Auris itself, which names the group of each message.
pub fn read_auris(file: &str, text: &str) -> Result<Schema, Problem> {
    check(file, text, true)
}

fn check(name: &str, text: &str, auris: bool) -> Result<Schema, Problem> {
    let file = File::parse(name, text.into())?;
    let root = file.root();
    let known: &[&str] = if auris {
        &["schema", "name", "version", "enum", "message"]
    } else {
        &[
            "schema",
            "name",
            "version",
            "reasons",
            "enum",
            "lease",
            "command",
            "state",
            "telemetry",
        ]
    };
    root.only(known)?;
    let title = root.text("name")?;
    small_name(&root, "name", title)?;
    let version = root
        .pins("version")
        .ok()
        .and_then(|v| <[u8; 2]>::try_from(v).ok());
    let Some(version) = version else {
        let text = "version has to be the major and the minor number, such as [1, 0]";
        return wrong(&root, "version", text);
    };

    let mut schema = Schema {
        file: name.into(),
        auris,
        name: title.into(),
        version,
        enums: Vec::new(),
        reasons: Vec::new(),
        leases: Vec::new(),
        messages: Vec::new(),
    };
    if root.has("reasons") {
        schema.reasons = numbered(&root, "reasons", 128)?;
    }
    // Rust and Dart have one name space for all of them.
    let mut names = HashSet::new();
    // Dart gets these beside them. The reasons may come later, and need their name then.
    let title = upper(title);
    let own =
        ["Reason", if auris { "Requests" } else { "Commands" }].map(|end| title.clone() + end);
    let mut once = |section: &Section, name: &str| {
        if own.iter().any(|own| own == name) {
            return used(section, name);
        }
        if names.insert(name.to_owned()) {
            return Ok(());
        }
        wrong(section, "name", format!("the name {name} is there twice"))
    };
    for section in root.tables("enum")? {
        section.only(&["name", "values"])?;
        let name = match section.text("name")? {
            // The product cannot have this one.
            "Reason" if auris => "Reason".into(),
            _ => type_name(&section)?,
        };
        once(&section, &name)?;
        schema.enums.push(Enum {
            values: numbered(&section, "values", 0)?,
            name,
            line: section.line,
        });
    }
    for section in root.tables("lease")? {
        section.only(&["id", "name"])?;
        let id = section.number("id", 0..=255)? as u8;
        let name = section.text("name")?;
        small_name(&section, "name", name)?;
        let same = |l: &&(String, u8)| l.1 == id || lower(&l.0) == lower(name);
        if let Some((other, _)) = schema.leases.iter().find(same) {
            let text = format!("the leases {other} and {name} have the same id or name");
            return wrong(&section, "id", text);
        }
        schema.leases.push((name.into(), id));
    }

    if auris {
        for section in root.tables("message")? {
            let message = auris_message(&section, &schema)?;
            once(&section, &message.name)?;
            schema.messages.push(message);
        }
        for (message, section) in schema.messages.iter().zip(root.tables("message")?) {
            let Some(reply) = &message.reply else {
                continue;
            };
            let same = |m: &&Message| m.name == *reply && m.group == message.group;
            if schema
                .messages
                .iter()
                .find(same)
                .is_none_or(|m| m.kind < 128)
            {
                let text = format!("there is no reply {reply} in the group {}", message.group);
                return wrong(&section, "reply", text);
            }
        }
    }
    for (key, class) in [
        ("command", Class::Request),
        ("state", Class::State),
        ("telemetry", Class::Telemetry),
    ] {
        for section in root.tables(key)? {
            let message = product_message(&section, class, &schema)?;
            once(&section, &message.name)?;
            let reply = message.reply.as_ref().map(|reply| Message {
                group: message.group,
                kind: message.kind + 128,
                name: reply.clone(),
                class: Class::Reply,
                role: None,
                lease: None,
                repeat: false,
                reply: None,
                secret: false,
                since: message.since,
                fields: Vec::new(),
                line: message.line,
            });
            schema.messages.push(message);
            if let Some(mut reply) = reply {
                once(&section, &reply.name)?;
                reply.fields = fields(&section, "reply", &schema, reply.since)?;
                large(&section, &schema, &reply, limits::MESSAGE - limits::SEAL)?;
                schema.messages.push(reply);
            }
        }
    }

    for (at, message) in schema.messages.iter().enumerate() {
        let id = (message.group, message.kind);
        if schema.messages[..at]
            .iter()
            .any(|m| (m.group, m.kind) == id)
        {
            return Err(Problem {
                file: name.into(),
                line: message.line,
                code: None,
                text: format!("another message has the same id as {}", message.name),
            });
        }
    }
    let records: Vec<_> = schema
        .messages
        .iter()
        .filter(|m| m.class == Class::State)
        .collect();
    let bytes: usize = records.iter().map(|m| schema.fields_most(m)).sum();
    if records.len() > limits::RECORDS || bytes > limits::RECORD_BYTES {
        let text = format!(
            "there are {} state records of together {bytes} bytes. At most {} of together {} bytes fit",
            records.len(),
            limits::RECORDS,
            limits::RECORD_BYTES
        );
        return wrong(&root, "state", text);
    }
    Ok(schema)
}

/// Which messages of a product a table makes.
fn product_message(section: &Section, class: Class, schema: &Schema) -> Result<Message, Problem> {
    let mut known = vec!["id", "name", "since", "fields"];
    if class == Class::Request {
        known.extend(["role", "lease", "repeat", "reply"]);
    }
    section.only(&known)?;
    // 255 is Refused in every group, and 0 is no kind.
    let id = section.number("id", 1..=126)? as u8;
    let name = type_name(section)?;
    if class == Class::Request {
        request_name(section, &name)?;
    }
    let since = minor(section, schema.version)?;
    let mut message = Message {
        group: 0x42,
        kind: 128 + id,
        name,
        class,
        role: None,
        lease: None,
        repeat: false,
        reply: None,
        secret: false,
        since,
        fields: fields(section, "fields", schema, since)?,
        line: section.line,
    };
    let limit = match class {
        Class::Request => {
            message.group = 0x40;
            message.kind = id;
            message.role = Some(role(section, &["user", "owner"])?);
            message.repeat = section.has("repeat") && section.flag("repeat")?;
            message.reply = Some(format!("{}Reply", message.name));
            if section.has("lease") {
                let name = section.text("lease")?;
                message.lease = schema.leases.iter().position(|l| l.0 == name);
                if message.lease.is_none() {
                    let text = format!("there is no [[lease]] with the name {name}");
                    return wrong(section, "lease", text);
                }
            }
            limits::COMMAND
        }
        Class::State => {
            message.group = 0x41;
            limits::MESSAGE - limits::SEAL
        }
        _ => limits::TELEMETRY,
    };
    large(section, schema, &message, limit)?;
    Ok(message)
}

fn auris_message(section: &Section, schema: &Schema) -> Result<Message, Problem> {
    let kind = section.number("kind", 1..=255)? as u8;
    let mut known = vec!["group", "kind", "name", "since", "secret", "fields"];
    if kind < 128 {
        known.extend(["role", "repeat", "reply"]);
    }
    section.only(&known)?;
    let since = minor(section, schema.version)?;
    let request = kind < 128;
    if request {
        request_name(section, section.text("name")?)?;
    }
    let message = Message {
        group: section.number("group", 0..=0x3F)? as u8,
        kind,
        name: type_name(section)?,
        class: if request {
            Class::Request
        } else {
            Class::Reply
        },
        role: request
            .then(|| role(section, &["none", "user", "owner"]))
            .transpose()?,
        lease: None,
        repeat: section.has("repeat") && section.flag("repeat")?,
        reply: request
            .then(|| section.text("reply").map(str::to_owned))
            .transpose()?,
        secret: section.has("secret") && section.flag("secret")?,
        since,
        fields: fields(section, "fields", schema, since)?,
        line: section.line,
    };
    large(section, schema, &message, limits::MESSAGE - limits::SEAL)?;
    Ok(message)
}

/// Nobody gets a permission by forgetting a line.
fn role(section: &Section, roles: &[&'static str]) -> Result<&'static str, Problem> {
    let found = section.word("role");
    let role = found.and_then(|word| roles.iter().find(|role| **role == word));
    match role {
        Some(role) => Ok(role),
        None => {
            let text = format!("role has to say who may send this: {}", roles.join(" or "));
            wrong(section, "role", text)
        }
    }
}

fn large(
    section: &Section,
    schema: &Schema,
    message: &Message,
    limit: usize,
) -> Result<(), Problem> {
    let size = schema.most(message);
    if size <= limit {
        return Ok(());
    }
    let text = format!(
        "{} can have {size} bytes. At most {limit} are allowed",
        message.name
    );
    wrong(section, "name", text)
}

fn fields(
    section: &Section,
    key: &str,
    schema: &Schema,
    message_since: u8,
) -> Result<Vec<Field>, Problem> {
    let mut fields: Vec<Field> = Vec::new();
    for section in section.tables(key)? {
        section.only(&["name", "type", "unit", "min", "max", "since", "default"])?;
        let name = section.text("name")?;
        small_name(&section, "name", name)?;
        // Dart has these beside the fields of state and telemetry.
        if ["revision", "count", "at_ms"].contains(&name) && !schema.auris {
            let text = format!("Auris adds {name} to messages itself. Choose another name");
            return wrong(&section, "name", text);
        }
        if fields.iter().any(|f| lower(&f.name) == lower(name)) {
            return wrong(&section, "name", format!("the field {name} is there twice"));
        }
        let kind = field_type(&section, schema)?;
        let unit = section.has("unit").then(|| section.text("unit"));
        let unit = unit.transpose()?.map(str::to_owned);
        if unit
            .as_ref()
            .is_some_and(|u| u.chars().any(char::is_control))
        {
            return wrong(&section, "unit", "a unit has to be one line of text");
        }
        let since = minor(&section, schema.version)?.max(message_since);
        let mut field = Field {
            name: name.into(),
            kind,
            min: None,
            max: None,
            unit,
            since,
            default: None,
            line: section.line,
        };
        bounds(&section, &mut field)?;
        if fields.last().is_some_and(|last| last.since > since) {
            let text =
                format!("{name} is older than the field before it. New fields go to the end");
            return wrong(&section, "since", text);
        }
        if since > message_since {
            field.default = Some(default(&section, schema, &field, &field.kind)?);
        } else if section.has("default") {
            let text = "only a field with a `since` that is newer than its message has a default";
            return wrong(&section, "default", text);
        }
        fields.push(field);
    }
    Ok(fields)
}

fn field_type(section: &Section, schema: &Schema) -> Result<Type, Problem> {
    let text = section.text("type")?;
    let single = |text: &str| {
        let number = |signed| {
            let bytes = match &text[1..] {
                "8" => 1,
                "16" => 2,
                "32" => 4,
                _ => return None,
            };
            Some(Type::Number { signed, bytes })
        };
        let found = schema.enums.iter().position(|e| e.name == text);
        match text.as_bytes().first()? {
            b'u' => number(false),
            b'i' => number(true),
            _ if text == "bool" => Some(Type::Bool),
            _ => found.map(Type::Enum),
        }
    };
    let list = || {
        let (item, count) = text.strip_prefix('[')?.strip_suffix(']')?.split_once(';')?;
        let count = count
            .trim()
            .parse()
            .ok()
            .filter(|n| (1..=255).contains(n))?;
        Some(Type::List(Box::new(single(item.trim())?), count))
    };
    let found = match text {
        "text" => Some(Type::Text),
        "bytes" => Some(Type::Bytes),
        _ => single(text).or_else(list),
    };
    match found {
        Some(found) => Ok(found),
        None => {
            let enums: Vec<_> = schema.enums.iter().map(|e| e.name.as_str()).collect();
            let enums = if enums.is_empty() {
                String::new()
            } else {
                format!(", the enums {}", enums.join(", "))
            };
            let text = format!(
                "there is no type {text:?}. The types are bool, u8, u16, u32, i8, i16, i32, text, bytes{enums}, and lists such as [u8; 4]"
            );
            wrong(section, "type", text)
        }
    }
}

/// The numbers that a type can hold.
fn range(signed: bool, bytes: u8) -> (i64, i64) {
    let values = 1_i64 << (8 * bytes);
    if signed {
        (-values / 2, values / 2 - 1)
    } else {
        (0, values - 1)
    }
}

fn bounds(section: &Section, field: &mut Field) -> Result<(), Problem> {
    let single = match &field.kind {
        Type::List(item, _) => item,
        single => single,
    };
    let (least, most) = match single {
        Type::Number { signed, bytes } => range(*signed, *bytes),
        Type::Text | Type::Bytes => {
            if section.has("min") {
                return wrong(section, "min", "a text or bytes have only a max");
            }
            if !section.has("max") {
                let text = "max is missing. It is the largest length in bytes";
                return wrong(section, "max", text);
            }
            (
                1,
                if field.kind == Type::Text {
                    255
                } else {
                    65_535
                },
            )
        }
        _ => {
            for key in ["min", "max"] {
                if section.has(key) {
                    return wrong(section, key, format!("this type has no {key}"));
                }
            }
            return Ok(());
        }
    };
    for (key, bound) in [("min", &mut field.min), ("max", &mut field.max)] {
        if section.has(key) {
            *bound = section.integer(key).filter(|n| (least..=most).contains(n));
            if bound.is_none() {
                let text = format!("{key} has to be a number from {least} to {most}");
                return wrong(section, key, text);
            }
        }
    }
    if field.min.unwrap_or(least) > field.max.unwrap_or(most) {
        return wrong(section, "min", "min is larger than max");
    }
    // A limit that the type has anyway needs no code. For a text it is needed.
    if matches!(single, Type::Number { .. }) {
        field.min = field.min.filter(|n| *n != least);
        field.max = field.max.filter(|n| *n != most);
    }
    Ok(())
}

fn default(
    section: &Section,
    schema: &Schema,
    field: &Field,
    kind: &Type,
) -> Result<Value, Problem> {
    let value = match kind {
        Type::Bool => section.flag("default").ok().map(Value::Bool),
        Type::Number { signed, bytes } => {
            let (least, most) = range(*signed, *bytes);
            let allowed = field.min.unwrap_or(least)..=field.max.unwrap_or(most);
            let number = section.integer("default");
            number.filter(|n| allowed.contains(n)).map(Value::Number)
        }
        Type::Enum(at) => section.word("default").and_then(|word| {
            let values = &schema.enums[*at].values;
            values
                .iter()
                .find(|v| v.0 == word)
                .map(|v| Value::Enum(v.1))
        }),
        Type::Text => section
            .word("default")
            .filter(|text| text.len() as i64 <= field.max.unwrap_or(0))
            .map(|text| Value::Text(text.into())),
        Type::Bytes => section
            .word("default")
            .filter(|text| text.is_empty())
            .map(|_| Value::Bytes(Vec::new())),
        // One value for all of them.
        Type::List(item, count) => {
            return default(section, schema, field, item).map(|v| Value::List(vec![v; *count]));
        }
    };
    match value {
        Some(value) => Ok(value),
        None => {
            let text = "a new field needs a default of its type, inside its limits. For bytes it is \"\", and for a list the value of every item";
            wrong(section, "default", text)
        }
    }
}

impl Schema {
    fn type_most(&self, kind: &Type, max: usize) -> usize {
        match kind {
            Type::Bool | Type::Enum(_) => 1,
            Type::Number { bytes, .. } => usize::from(*bytes),
            Type::Text => 1 + max,
            Type::Bytes => 2 + max,
            Type::List(item, count) => count * self.type_most(item, max),
        }
    }

    /// The largest size of the fields.
    pub fn fields_most(&self, message: &Message) -> usize {
        let size = |f: &Field| self.type_most(&f.kind, f.max.unwrap_or(0) as usize);
        message.fields.iter().map(size).sum()
    }

    /// The largest size of a message.
    pub fn most(&self, message: &Message) -> usize {
        let own = match message.class {
            Class::Request | Class::Reply => 0,
            Class::State => 4,
            Class::Telemetry => 6,
        };
        HEADER + own + self.fields_most(message)
    }
}

impl Message {
    /// The minor versions that added fields.
    pub fn steps(&self) -> Vec<u8> {
        let mut steps: Vec<_> = self.fields.iter().map(|f| f.since).collect();
        steps.dedup();
        steps.retain(|since| *since > self.since);
        steps
    }

    /// Whether it holds a text or bytes, which stay in the buffer that they were read from.
    pub fn borrows(&self) -> bool {
        let borrows = |f: &Field| matches!(f.kind, Type::Text | Type::Bytes);
        self.fields.iter().any(borrows)
    }
}
