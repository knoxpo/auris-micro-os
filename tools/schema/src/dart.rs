//! The Dart code for the app. Its parameters and the name of its import begin with `$`, so that no
//! field can have their name.

use std::fmt::Write;

use crate::samples::{AT_MS, COUNT, REVISION};
use crate::schema::{Class, Enum, Field, Message, Schema, Type, Value};
use crate::{lower, made_from, rust, upper};

pub fn code(schema: &Schema, runtime: &str) -> String {
    let [major, minor] = schema.version;
    let title = upper(&schema.name);
    let mut out = made_from(schema);
    let text = schema
        .messages
        .iter()
        .any(|m| m.fields.iter().any(|f| f.kind == Type::Text));
    if text {
        out += "\nimport 'dart:convert' as $convert;\n";
    }
    let _ = write!(
        out,
        "
import '{runtime}';

/// The major and the minor version of the schema.
const {}Version = [{major}, {minor}];
",
        lower(&schema.name)
    );
    for (name, id) in &schema.leases {
        let _ = write!(
            out,
            "\n/// The scope of the lease `{name}`.\nconst {}Lease = {id};\n",
            lower(name)
        );
    }
    for one in &schema.enums {
        enumeration(&mut out, one);
    }
    if !schema.reasons.is_empty() {
        let reasons = Enum {
            // Beside the reasons of Auris, in one app.
            name: format!("{title}Reason"),
            values: schema.reasons.clone(),
            line: None,
        };
        enumeration(&mut out, &reasons);
    }
    for message in &schema.messages {
        class(&mut out, schema, message);
    }
    requests(&mut out, schema, &title);
    answers(&mut out, schema, &title);
    out
}

fn enumeration(out: &mut String, one: &Enum) {
    let name = &one.name;
    let mut constants = String::new();
    let mut names = String::new();
    let mut all = Vec::new();
    for (value, number) in &one.values {
        let value = lower(value);
        let _ = write!(constants, "\n  static const {value} = {name}({number});");
        let _ = write!(names, "\n        {number} => '{value}',");
        all.push(value);
    }
    let _ = write!(
        out,
        "
/// A newer device may send a value that is not known here.
class {name} {{
  const {name}(this.value);
{constants}

  static const values = [{}];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is {name} && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {{{names}
        _ => 'unknown value $value',
      }};
}}
",
        all.join(", ")
    );
}

fn type_name(schema: &Schema, kind: &Type) -> String {
    match kind {
        Type::Bool => "bool".into(),
        Type::Number { .. } => "int".into(),
        Type::Enum(at) => schema.enums[*at].name.clone(),
        Type::Text => "String".into(),
        Type::Bytes => "List<int>".into(),
        Type::List(item, _) => format!("List<{}>", type_name(schema, item)),
    }
}

/// The function of the reader and the writer.
fn call(kind: &Type) -> String {
    match kind {
        Type::Bool => "flag".into(),
        Type::Number { signed, bytes } => {
            format!("{}{}", if *signed { 'i' } else { 'u' }, 8 * bytes)
        }
        Type::Enum(_) => "u8".into(),
        Type::Text => "text".into(),
        Type::Bytes => "bytes".into(),
        Type::List(..) => unreachable!("a list has no function of its own"),
    }
}

fn read(schema: &Schema, kind: &Type) -> String {
    match kind {
        Type::Enum(at) => format!("{}($from.u8())", schema.enums[*at].name),
        Type::List(item, count) => {
            let item = read(schema, item);
            format!("[for (var $at = 0; $at < {count}; $at += 1) {item}]")
        }
        single => format!("$from.{}()", call(single)),
    }
}

fn text(value: &str) -> String {
    let mut out = String::from("'");
    for c in value.chars() {
        match c {
            '\'' | '\\' | '$' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            _ if c.is_alphanumeric() => out.push(c),
            _ => {
                let _ = write!(out, "\\u{{{:X}}}", c as u32);
            }
        }
    }
    out + "'"
}

/// A value as Dart code that is constant.
fn value(schema: &Schema, kind: &Type, value: &Value) -> String {
    let list = |values: Vec<String>| format!("[{}]", values.join(", "));
    match (kind, value) {
        (_, Value::Bool(value)) => value.to_string(),
        (_, Value::Number(value)) => value.to_string(),
        (_, Value::Text(value)) => text(value),
        (_, Value::Bytes(value)) => list(value.iter().map(u8::to_string).collect()),
        (Type::Enum(at), Value::Enum(number)) => {
            let one = &schema.enums[*at];
            let name = one.values.iter().find(|v| v.1 == *number);
            format!(
                "{}.{}",
                one.name,
                name.map_or(String::new(), |v| lower(&v.0))
            )
        }
        (Type::List(item, _), Value::List(values)) => list(
            values
                .iter()
                .map(|v| self::value(schema, item, v))
                .collect(),
        ),
        _ => unreachable!("a value of another type"),
    }
}

/// The same as a default of a parameter, which has to be constant.
fn constant(schema: &Schema, kind: &Type, default: &Value) -> String {
    match kind {
        Type::Bytes | Type::List(..) => format!("const {}", value(schema, kind, default)),
        _ => value(schema, kind, default),
    }
}

/// A message with these values, for the tests.
pub fn construct(schema: &Schema, message: &Message, values: &[Value]) -> String {
    let mut parts = match message.class {
        Class::State => vec![format!("revision: {REVISION}")],
        Class::Telemetry => vec![format!("count: {COUNT}"), format!("atMs: {AT_MS}")],
        _ => Vec::new(),
    };
    for (field, one) in message.fields.iter().zip(values) {
        parts.push(format!(
            "{}: {}",
            lower(&field.name),
            value(schema, &field.kind, one)
        ));
    }
    format!("{}({})", message.name, parts.join(", "))
}

/// The parts of `isKept`: the limits of a field.
fn kept(field: &Field) -> Vec<String> {
    let name = lower(&field.name);
    let limit = |place: &str| {
        let least = field.min.map(|min| format!("{place} >= {min}"));
        let most = field.max.map(|max| format!("{place} <= {max}"));
        least.into_iter().chain(most).collect::<Vec<_>>()
    };
    match &field.kind {
        Type::Text => limit(&format!("$convert.utf8.encode({name}).length")),
        Type::Bytes => limit(&format!("{name}.length")),
        Type::List(_, count) => {
            let mut parts = vec![format!("{name}.length == {count}")];
            let each = limit("$item");
            if !each.is_empty() {
                parts.push(format!("{name}.every(($item) => {})", each.join(" && ")));
            }
            parts
        }
        _ => limit(&name),
    }
}

/// What the constructor takes, and a function that makes the message.
fn parameters(schema: &Schema, message: &Message, constructor: bool) -> String {
    let mut parts = Vec::new();
    if constructor {
        parts.extend(
            own(message)
                .iter()
                .map(|(name, _)| format!("required this.{name}")),
        );
    }
    for field in &message.fields {
        let name = lower(&field.name);
        let typed = if constructor {
            format!("this.{name}")
        } else {
            format!("{} {name}", type_name(schema, &field.kind))
        };
        parts.push(match &field.default {
            None => format!("required {typed}"),
            Some(default) => format!("{typed} = {}", constant(schema, &field.kind, default)),
        });
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", parts.join(", "))
    }
}

/// The fields that Auris adds, with their functions.
fn own(message: &Message) -> &'static [(&'static str, &'static str)] {
    match message.class {
        Class::State => &[("revision", "u32")],
        Class::Telemetry => &[("count", "u16"), ("atMs", "u32")],
        Class::Request | Class::Reply => &[],
    }
}

fn class(out: &mut String, schema: &Schema, message: &Message) {
    let name = &message.name;
    let state = message.class == Class::State;
    let base = if state { "StateRecord" } else { "Message" };
    let _ = write!(
        out,
        "
class {name} extends {base} {{
  const {name}({});

  factory {name}.read(Reader $from) {{",
        parameters(schema, message, true)
    );
    let mut arguments = Vec::new();
    for (own, function) in own(message) {
        let _ = write!(out, "\n    final {own} = $from.{function}();");
        arguments.push(format!("{own}: {own}"));
    }
    for field in &message.fields {
        let name = lower(&field.name);
        let _ = match &field.default {
            None => write!(out, "\n    final {name} = {};", read(schema, &field.kind)),
            Some(default) => write!(
                out,
                "\n    {} {name} = {};",
                type_name(schema, &field.kind),
                constant(schema, &field.kind, default)
            ),
        };
        arguments.push(format!("{name}: {name}"));
    }
    for step in message.steps() {
        *out += "\n    if (!$from.isEmpty) {";
        for field in message.fields.iter().filter(|f| f.since == step) {
            let _ = write!(
                out,
                "\n      {} = {};",
                lower(&field.name),
                read(schema, &field.kind)
            );
        }
        *out += "\n    }";
    }
    let new = if arguments.is_empty() { "const " } else { "" };
    let _ = write!(
        out,
        "
    final $message = {new}{name}({});
    $message.check();
    return $message;
  }}
",
        arguments.join(", ")
    );
    for (own, _) in own(message) {
        let replaces = if state { "  @override\n" } else { "" };
        let _ = write!(out, "\n{replaces}  final int {own};\n");
    }
    for field in &message.fields {
        *out += "\n";
        if let Some(about) = rust::about(field, schema.version) {
            let _ = writeln!(out, "  /// {about}");
        }
        let _ = writeln!(
            out,
            "  final {} {};",
            type_name(schema, &field.kind),
            lower(&field.name)
        );
    }
    let _ = write!(
        out,
        "
  static const groupId = {};
  static const kindId = {};

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;
",
        message.group, message.kind
    );
    if let Some(reply) = &message.reply {
        let _ = write!(
            out,
            "
  @override
  int get messageReply => {reply}.kindId;
"
        );
    }
    if message.repeat {
        *out += "\n  @override\n  bool get mayRepeat => true;\n";
    }
    let limits: Vec<_> = message.fields.iter().flat_map(kept).collect();
    if !limits.is_empty() {
        let _ = write!(
            out,
            "
  @override
  bool get isKept => {};
",
            limits.join(" && ")
        );
    }
    let mut body = String::new();
    for (own, function) in own(message) {
        let _ = write!(body, "\n    $to.{function}({own});");
    }
    for field in &message.fields {
        let name = lower(&field.name);
        let one = |kind: &Type, place: &str| {
            let value = if matches!(kind, Type::Enum(_)) {
                ".value"
            } else {
                ""
            };
            format!("$to.{}({place}{value});", call(kind))
        };
        let _ = match &field.kind {
            Type::List(item, _) => write!(
                body,
                "\n    for (final $item in {name}) {{\n      {}\n    }}",
                one(item, "$item")
            ),
            single => write!(body, "\n    {}", one(single, &name)),
        };
    }
    if !body.is_empty() {
        body += "\n  ";
    }
    let _ = write!(
        out,
        "
  @override
  void writeTo(Writer $to) {{{body}}}
}}
"
    );
}

/// One function for each request.
fn requests(out: &mut String, schema: &Schema, title: &str) {
    let kind = if schema.auris { "Requests" } else { "Commands" };
    let mut functions = String::new();
    for message in &schema.messages {
        // The connection sends these itself. Its proof is not built.
        let (Some(reply), Some(role)) = (&message.reply, message.role) else {
            continue;
        };
        if role == "none" {
            continue;
        }
        let name = &message.name;
        let mut about = format!("Needs the role `{role}`");
        if let Some(lease) = message.lease {
            let _ = write!(about, ", and the lease `{}`", schema.leases[lease].0);
        }
        about += if message.repeat {
            ". Doing it twice is the same as once."
        } else {
            ". Never send it again without looking at the state first."
        };
        if message.since > 0 {
            let _ = write!(
                about,
                " Since version {}.{}.",
                schema.version[0], message.since
            );
        }
        let arguments: Vec<_> = message
            .fields
            .iter()
            .map(|f| format!("{0}: {0}", lower(&f.name)))
            .collect();
        let new = if arguments.is_empty() { "const " } else { "" };
        let _ = write!(
            functions,
            "
  /// {about}
  Future<{reply}> {}({}) async =>
      {reply}.read(await _client.request({new}{name}({})));
",
            lower(name),
            parameters(schema, message, false),
            arguments.join(", ")
        );
    }
    if functions.is_empty() {
        return;
    }
    let _ = write!(
        out,
        "
/// One function for each request. It ends with the reply, or throws [RequestRefused] or [NoAnswer].
class {title}{kind} {{
  const {title}{kind}(this._client);

  final Client _client;
{functions}}}
"
    );
}

/// Reads what a device sends.
fn answers(out: &mut String, schema: &Schema, title: &str) {
    let mut arms = String::new();
    for message in schema.messages.iter().filter(|m| m.class != Class::Request) {
        let name = &message.name;
        let _ = write!(
            arms,
            "\n      ({name}.groupId, {name}.kindId) => {name}.read(fields),"
        );
    }
    if arms.is_empty() {
        return;
    }
    let _ = write!(
        out,
        "
/// A message of the device, or null if it is from a newer version and not known here.
Message? read{title}Message(Header header, Reader fields) =>
    switch ((header.group, header.kind)) {{{arms}
      _ => null,
    }};
"
    );
}
