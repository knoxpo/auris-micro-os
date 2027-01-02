//! The Rust code for the device. It names everything by its full path, so that no name of a product
//! can get in its way.

use std::fmt::Write;

use crate::schema::{Class, Enum, Field, Message, Schema, Type, Value};
use crate::{made_from, upper};

const FROM: &str = "from: &mut ::auris_protocol::Reader<";
const RESULT: &str = "::core::result::Result<Self, ::auris_protocol::Wrong>";

pub fn code(schema: &Schema) -> String {
    let [major, minor] = schema.version;
    let generated = auris_protocol::GENERATED;
    let mut out = made_from(schema);
    let _ = write!(
        out,
        "
const _: () = assert!(
    ::auris_protocol::GENERATED == {generated},
    \"this file is from another version of Auris. Make it again with auris-schema\"
);

/// The major and the minor version of the schema.
pub const VERSION: [u8; 2] = [{major}, {minor}];
"
    );
    for (name, id) in &schema.leases {
        let _ = write!(
            out,
            "
/// The scope of the lease `{name}`.
pub const LEASE_{}: u8 = {id};
",
            name.to_uppercase()
        );
    }
    if !schema.leases.is_empty() {
        let ids: Vec<_> = schema.leases.iter().map(|l| l.1.to_string()).collect();
        let _ = write!(
            out,
            "
/// The scopes of all leases, for `Leases::new`.
pub const LEASES: [u8; {}] = [{}];
",
            ids.len(),
            ids.join(", ")
        );
    }
    for one in &schema.enums {
        enumeration(&mut out, one, "", true);
    }
    if !schema.reasons.is_empty() {
        let reasons = Enum {
            name: "Reason".into(),
            values: schema.reasons.clone(),
            line: None,
        };
        let about =
            "\n/// Why the product says no. The reasons of Auris are in `auris_protocol::auris`.";
        enumeration(&mut out, &reasons, about, false);
    }
    for message in &schema.messages {
        structure(&mut out, schema, message);
    }
    stores(&mut out, schema);
    requests(&mut out, schema);
    out
}

/// The types that hold all records, and the readings that wait.
fn stores(out: &mut String, schema: &Schema) {
    let sizes = |class| {
        let all = schema.messages.iter().filter(move |m| m.class == class);
        all.map(|m| (m.kind - 128, schema.fields_most(m)))
    };
    let records: Vec<_> = sizes(Class::State).collect();
    if !records.is_empty() {
        let all: Vec<_> = records.iter().map(|r| format!("{r:?}")).collect();
        let bytes: usize = records.iter().map(|r| r.1).sum();
        let _ = write!(
            out,
            "
/// The state records of the product.
pub enum Records {{}}

impl ::auris_protocol::Records for Records {{
    const ALL: &'static [(u8, usize)] = &[{}];
}}

/// What the device is now, with the {bytes} bytes of its records.
pub type State = ::auris_protocol::State<Records, {}, {bytes}>;
",
            all.join(", "),
            records.len()
        );
    }
    if let Some(most) = sizes(Class::Telemetry).map(|r| r.1).max() {
        // The count and the time come before the values.
        let _ = write!(
            out,
            "
/// The readings that wait for the phones.
pub type Readings = ::auris_protocol::Readings<{}>;
",
            most + 6
        );
    }
}

fn enumeration(out: &mut String, one: &Enum, about: &str, read: bool) {
    let name = &one.name;
    let mut variants = String::new();
    let mut arms = String::new();
    for (value, number) in &one.values {
        let value = upper(value);
        let _ = write!(variants, "\n    {value} = {number},");
        let _ = write!(arms, "\n            {number} => Self::{value},");
    }
    let _ = write!(
        out,
        "{about}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum {name} {{{variants}
}}

impl ::core::convert::From<{name}> for u8 {{
    fn from(value: {name}) -> Self {{
        value as u8
    }}
}}
"
    );
    if read {
        let _ = write!(
            out,
            "
impl ::auris_protocol::Encode for {name} {{
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {{
        to.put(&(*self as u8));
    }}
}}

impl ::auris_protocol::Decode<'_> for {name} {{
    fn decode({FROM}'_>) -> {RESULT} {{
        ::core::result::Result::Ok(match from.value::<u8>()? {{{arms}
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        }})
    }}
}}
"
        );
    }
}

fn type_name(schema: &Schema, kind: &Type) -> String {
    match kind {
        Type::Bool => "bool".into(),
        Type::Number { signed, bytes } => {
            format!("{}{}", if *signed { 'i' } else { 'u' }, 8 * bytes)
        }
        Type::Enum(at) => schema.enums[*at].name.clone(),
        Type::Text => "&'a str".into(),
        Type::Bytes => "&'a [u8]".into(),
        Type::List(item, count) => format!("[{}; {count}]", type_name(schema, item)),
    }
}

/// A value as Rust code.
pub fn value(schema: &Schema, kind: &Type, value: &Value) -> String {
    match (kind, value) {
        (_, Value::Bool(value)) => value.to_string(),
        (_, Value::Number(value)) => value.to_string(),
        (_, Value::Text(value)) => format!("{value:?}"),
        (_, Value::Bytes(value)) => match value.first() {
            Some(first) if value.iter().all(|b| b == first) => {
                format!("&[{first}; {}]", value.len())
            }
            _ => format!("&{value:?}"),
        },
        (Type::Enum(at), Value::Enum(number)) => {
            let one = &schema.enums[*at];
            let name = one.values.iter().find(|v| v.1 == *number);
            format!(
                "{}::{}",
                one.name,
                name.map_or(String::new(), |v| upper(&v.0))
            )
        }
        (Type::List(item, _), Value::List(values)) => {
            let values: Vec<_> = values
                .iter()
                .map(|v| self::value(schema, item, v))
                .collect();
            format!("[{}]", values.join(", "))
        }
        _ => unreachable!("a value of another type"),
    }
}

/// Unit, limits and version, for people.
pub fn about(field: &Field, version: [u8; 2]) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(unit) = &field.unit {
        parts.push(format!("In {unit}."));
    }
    let bytes = match field.kind {
        Type::Text | Type::Bytes => " bytes",
        _ => "",
    };
    match (field.min, field.max) {
        (Some(min), Some(max)) => parts.push(format!("From {min} to {max}{bytes}.")),
        (Some(min), None) => parts.push(format!("At least {min}{bytes}.")),
        (None, Some(max)) => parts.push(format!("At most {max}{bytes}.")),
        (None, None) => {}
    }
    if field.default.is_some() {
        parts.push(format!("Since version {}.{}.", version[0], field.since));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The limit of a field as a condition.
fn kept(field: &Field) -> Option<String> {
    let limit = |place: &str, star: &str| match (field.min, field.max) {
        (Some(min), Some(max)) => {
            let borrow = if star.is_empty() { "&" } else { "" };
            Some(format!("({min}..={max}).contains({borrow}{place})"))
        }
        (Some(min), None) => Some(format!("{star}{place} >= {min}")),
        (None, Some(max)) => Some(format!("{star}{place} <= {max}")),
        (None, None) => None,
    };
    let name = &field.name;
    match field.kind {
        Type::List(..) => {
            limit("item", "*").map(|limit| format!("self.{name}.iter().all(|item| {limit})"))
        }
        Type::Text | Type::Bytes => limit(&format!("self.{name}.len()"), ""),
        _ => limit(&format!("self.{name}"), ""),
    }
}

fn structure(out: &mut String, schema: &Schema, message: &Message) {
    let name = &message.name;
    let borrows = message.borrows();
    let (life, any) = if borrows { ("<'a>", "<'_>") } else { ("", "") };

    // The struct.
    let derive = if message.secret {
        "Clone, Copy, PartialEq, Eq"
    } else {
        "Clone, Copy, Debug, PartialEq, Eq"
    };
    let _ = write!(out, "\n#[derive({derive})]\npub struct {name}");
    if message.fields.is_empty() {
        *out += ";\n";
    } else {
        let _ = writeln!(out, "{life} {{");
        for field in &message.fields {
            if let Some(about) = about(field, schema.version) {
                let _ = writeln!(out, "    /// {about}");
            }
            let _ = writeln!(
                out,
                "    pub {}: {},",
                field.name,
                type_name(schema, &field.kind)
            );
        }
        *out += "}\n";
    }
    if message.secret {
        let _ = write!(
            out,
            "
/// Its content never goes into a log.
impl ::core::fmt::Debug for {name}{any} {{
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {{
        f.write_str(\"{name}(..)\")
    }}
}}
"
        );
    }

    // Its place.
    let _ = match message.class {
        Class::Request | Class::Reply => write!(
            out,
            "
impl ::auris_protocol::Message for {name}{any} {{
    const GROUP: u8 = {:#04x};
    const KIND: u8 = {};
    const MOST: usize = {};
}}
",
            message.group,
            message.kind,
            schema.most(message)
        ),
        Class::State | Class::Telemetry => write!(
            out,
            "
impl ::auris_protocol::{} for {name}{any} {{
    const ID: u8 = {};
    const MOST: usize = {};
}}
",
            if message.class == Class::State {
                "Record"
            } else {
                "Telemetry"
            },
            message.kind - 128,
            schema.fields_most(message)
        ),
    };

    // The limits, writing and reading.
    let limits: Vec<_> = message.fields.iter().filter_map(kept).collect();
    let limited = !limits.is_empty();
    if limited {
        let _ = write!(
            out,
            "
impl {name}{any} {{
    fn is_kept(&self) -> bool {{
        {}
    }}
}}
",
            limits.join("\n            && ")
        );
    }
    let mut body = String::new();
    if limited {
        body += "\n        to.limit(self.is_kept());";
    }
    for field in &message.fields {
        let _ = write!(body, "\n        to.put(&self.{});", field.name);
    }
    let to = if body.is_empty() { "_" } else { "to" };
    let _ = write!(
        out,
        "
impl ::auris_protocol::Encode for {name}{any} {{
    fn encode(&self, {to}: &mut ::auris_protocol::Writer<'_>) {{{body}
    }}
}}
"
    );
    let (implements, life) = if borrows {
        ("impl<'a>", "'a")
    } else {
        ("impl", "'_")
    };
    let own = if borrows { "<'a>" } else { "" };
    let _ = write!(
        out,
        "\n{implements} ::auris_protocol::Decode<{life}> for {name}{own} {{\n"
    );
    if message.fields.is_empty() {
        let _ = write!(
            out,
            "    fn decode(_: &mut ::auris_protocol::Reader<{life}>) -> {RESULT} {{
        ::core::result::Result::Ok(Self)
    }}
}}
"
        );
        return;
    }
    let steps = message.steps();
    let mutable = if steps.is_empty() { "" } else { "mut " };
    let _ = write!(
        out,
        "    fn decode({FROM}{life}>) -> {RESULT} {{\n        let {mutable}message = Self {{"
    );
    for field in &message.fields {
        let first = match &field.default {
            None => "from.value()?".into(),
            Some(default) => value(schema, &field.kind, default),
        };
        let _ = write!(out, "\n            {}: {first},", field.name);
    }
    *out += "\n        };";
    for step in steps {
        *out += "\n        if !from.is_empty() {";
        for field in message.fields.iter().filter(|f| f.since == step) {
            let _ = write!(out, "\n            message.{} = from.value()?;", field.name);
        }
        *out += "\n        }";
    }
    if limited {
        *out += "
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }";
    }
    *out += "\n        ::core::result::Result::Ok(message)\n    }\n}\n";
}

/// The enum of all requests, with its rules.
fn requests(out: &mut String, schema: &Schema) {
    let requests: Vec<_> = schema
        .messages
        .iter()
        .filter(|m| m.class == Class::Request)
        .collect();
    let borrows = requests.iter().any(|m| m.borrows());
    let (name, about) = if schema.auris {
        ("Request", "What a phone can ask of Auris.")
    } else {
        ("Command", "The commands of the product.")
    };
    let (life, any) = if borrows { ("<'a>", "'a") } else { ("", "'_") };
    let implements = if borrows { "impl<'a>" } else { "impl" };
    let mut variants = String::new();
    let mut rules = String::new();
    let mut reads = String::new();
    for message in &requests {
        let (group, kind) = (message.group, message.kind);
        let own = if message.borrows() { "<'a>" } else { "" };
        let _ = write!(variants, "\n    {0}({0}{own}),", message.name);
        let role = upper(message.role.unwrap_or("owner"));
        let lease = match message.lease {
            Some(at) => format!(
                "::core::option::Option::Some(LEASE_{})",
                schema.leases[at].0.to_uppercase()
            ),
            None => "::core::option::Option::None".into(),
        };
        let reply = schema
            .messages
            .iter()
            .find(|m| Some(&m.name) == message.reply.as_ref());
        let _ = write!(
            rules,
            "
            ({group:#04x}, {kind}) => (::auris_protocol::auris::Role::{role}, {lease}, {}),",
            reply.map_or(0, |m| m.kind)
        );
        let _ = write!(
            reads,
            "\n            ({group:#04x}, {kind}) => Self::{}(from.value()?),",
            message.name
        );
    }
    // Without a single request, nothing would ever be read or built.
    let (from, rule, read) = if requests.is_empty() {
        (
            "_",
            "        ::core::option::Option::None".to_owned(),
            "        ::core::result::Result::Err(::auris_protocol::Wrong::Malformed)".to_owned(),
        )
    } else {
        (
            "from",
            format!(
                "        let (role, lease, reply) = match (group, kind) {{{rules}
            _ => return ::core::option::Option::None,
        }};
        ::core::option::Option::Some(::auris_protocol::Rule {{ role, lease, reply }})"
            ),
            format!(
                "        ::core::result::Result::Ok(match (group, kind) {{{reads}
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::Malformed),
        }})"
            ),
        )
    };
    let unused = if requests.is_empty() { "_" } else { "" };
    let _ = write!(
        out,
        "
/// {about}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum {name}{life} {{{variants}
}}

{implements} ::auris_protocol::Requests<{any}> for {name}{life} {{
    const VERSION: [u8; 2] = VERSION;

    fn rule({unused}group: u8, {unused}kind: u8) -> ::core::option::Option<::auris_protocol::Rule> {{
{rule}
    }}

    fn read(
        {unused}group: u8,
        {unused}kind: u8,
        {from}: &mut ::auris_protocol::Reader<{any}>,
    ) -> {RESULT} {{
{read}
    }}
}}
"
    );
}
