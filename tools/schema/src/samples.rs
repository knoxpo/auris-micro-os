//! Test messages for both languages. The bytes in them are made here, by code of its own, so that a
//! mistake in the reading and writing of one side does not hide itself.

use std::fmt::Write;

use crate::schema::{Class, Field, Message, Schema, Type, Value};
use crate::{dart, made_from, rust};

/// What a test sends as the number of the message.
const NUMBER: u16 = 0x0107;
/// The fields that Auris adds: the revision of a record, or the count and the time of a reading.
pub const REVISION: u32 = 0x8000_002A;
pub const COUNT: u16 = 0xFFFE;
pub const AT_MS: u32 = 0xF000_EA60;

/// One value as bytes.
fn encode(value: &Value, kind: &Type) -> Vec<u8> {
    match (value, kind) {
        (Value::Bool(value), _) => vec![u8::from(*value)],
        (Value::Enum(value), _) => vec![*value],
        // The lowest bytes of a negative number are its two's complement in any size.
        (Value::Number(value), Type::Number { bytes, .. }) => {
            value.to_le_bytes()[..usize::from(*bytes)].to_vec()
        }
        (Value::Text(value), _) => [&[value.len() as u8], value.as_bytes()].concat(),
        (Value::Bytes(value), _) => {
            let length = value.len();
            [&[length as u8, (length >> 8) as u8], value.as_slice()].concat()
        }
        (Value::List(values), Type::List(item, _)) => {
            values.iter().flat_map(|v| encode(v, item)).collect()
        }
        _ => unreachable!("a value of another type"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Least,
    Most,
    Between,
}

fn number(field: &Field, signed: bool, bytes: u8, pick: Pick) -> i64 {
    let values = 1_i64 << (8 * bytes);
    let first = if signed { -values / 2 } else { 0 };
    let least = field.min.unwrap_or(first);
    let most = field.max.unwrap_or(first + values - 1);
    match pick {
        Pick::Least => least,
        Pick::Most => most,
        // Each byte is another one, so that a wrong order is seen.
        Pick::Between => (0x1234_5678 >> (32 - 8 * u32::from(bytes))).clamp(least, most),
    }
}

fn sample(schema: &Schema, field: &Field, kind: &Type, pick: Pick) -> Value {
    let length = field.max.unwrap_or(0) as usize;
    match kind {
        Type::Bool => Value::Bool(pick != Pick::Least),
        Type::Number { signed, bytes } => Value::Number(number(field, *signed, *bytes, pick)),
        Type::Enum(at) => {
            let values = schema.enums[*at].values.iter().map(|v| v.1);
            let value = match pick {
                Pick::Least => values.min(),
                _ => values.max(),
            };
            Value::Enum(value.unwrap_or(0))
        }
        Type::Text => Value::Text(match pick {
            Pick::Least => String::new(),
            // Two bytes for each letter. The limit counts bytes.
            Pick::Most => "ü".repeat(length / 2) + &"a".repeat(length % 2),
            Pick::Between => "\u{feff}$'\"\\".chars().take(length / 3).collect(),
        }),
        Type::Bytes => Value::Bytes(match pick {
            Pick::Least => Vec::new(),
            Pick::Most => vec![0xAB; length],
            Pick::Between => (1..=length.min(5) as u8).collect(),
        }),
        Type::List(item, count) => {
            // The first item is another one than the rest.
            let first = if pick == Pick::Between {
                Pick::Least
            } else {
                pick
            };
            let mut values = vec![sample(schema, field, item, pick); *count];
            values[0] = sample(schema, field, item, first);
            Value::List(values)
        }
    }
}

/// Bytes that are no value of a field, and whether they are outside of its limits, or no value at all.
struct Bad {
    bytes: Vec<u8>,
    limit: bool,
    /// An app takes a value of an enum that it does not know.
    only_device: bool,
}

fn bad(schema: &Schema, field: &Field, kind: &Type) -> Vec<Bad> {
    let one = |bytes, limit| Bad {
        bytes,
        limit,
        only_device: false,
    };
    match kind {
        Type::Bool => vec![one(vec![2], false)],
        Type::Number { .. } => {
            let beyond = [field.min.map(|n| n - 1), field.max.map(|n| n + 1)];
            let beyond = beyond.into_iter().flatten();
            beyond
                .map(|n| one(encode(&Value::Number(n), kind), true))
                .collect()
        }
        Type::Enum(at) => {
            let values = &schema.enums[*at].values;
            let unknown = (0..=255).rev().find(|n| values.iter().all(|v| v.1 != *n));
            let bad = |n| Bad {
                bytes: vec![n],
                limit: true,
                only_device: true,
            };
            unknown.map(bad).into_iter().collect()
        }
        Type::Text => {
            let max = field.max.unwrap_or(0) as usize;
            let mut found = vec![one(vec![1, 0xFF], false)];
            if max < 255 {
                found.push(one(encode(&Value::Text("a".repeat(max + 1)), kind), true));
            }
            found
        }
        Type::Bytes => {
            let long = vec![0; field.max.unwrap_or(0) as usize + 1];
            vec![one(encode(&Value::Bytes(long), kind), true)]
        }
        Type::List(item, count) => {
            let good = sample(schema, field, item, Pick::Between);
            let before = encode(&good, item).repeat(count - 1);
            let mut found = bad(schema, field, item);
            for bad in &mut found {
                bad.bytes.splice(0..0, before.iter().copied());
            }
            found
        }
    }
}

/// What a language needs to write its tests.
struct Language {
    /// A message with these values.
    message: fn(&Schema, &Message, &[Value]) -> String,
    /// The type of a message, for reading.
    read: fn(&Message) -> String,
    device: bool,
    indent: &'static str,
    quote: char,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn tests(schema: &Schema, message: &Message, language: &Language) -> String {
    let mut before = vec![message.group, message.kind];
    before.extend(NUMBER.to_le_bytes());
    match message.class {
        Class::State => before.extend(REVISION.to_le_bytes()),
        Class::Telemetry => {
            before.extend(COUNT.to_le_bytes());
            before.extend(AT_MS.to_le_bytes());
        }
        _ => {}
    }
    let write = |values: &[Value]| (language.message)(schema, message, values);
    let read = (language.read)(message);
    let (i, q) = (language.indent, language.quote);
    let mut out = String::new();
    let mut seen = Vec::new();
    for pick in [Pick::Between, Pick::Least, Pick::Most] {
        let sample = |f: &Field| sample(schema, f, &f.kind, pick);
        let values: Vec<_> = message.fields.iter().map(sample).collect();
        let parts: Vec<_> = message
            .fields
            .iter()
            .zip(&values)
            .map(|(f, v)| encode(v, &f.kind))
            .collect();
        let bytes = [before.clone(), parts.concat()].concat();
        if seen.contains(&bytes) {
            continue;
        }
        seen.push(bytes.clone());
        let _ = writeln!(
            out,
            "{i}good({}, {q}{}{q}{read});",
            write(&values),
            hex(&bytes)
        );
        if pick != Pick::Between {
            continue;
        }

        // From a newer version.
        let longer = [bytes.as_slice(), &[0xFF]].concat();
        let _ = writeln!(
            out,
            "{i}other({}, {q}{}{q}{read});",
            write(&values),
            hex(&longer)
        );
        // From an older one, which ends before the fields of a step.
        let mut ends = Vec::new();
        for step in message.steps() {
            let known = message.fields.iter().take_while(|f| f.since < step).count();
            let bytes = [before.clone(), parts[..known].concat()].concat();
            ends.push(bytes.len());
            let older: Vec<_> = message
                .fields
                .iter()
                .zip(&values)
                .map(|(f, v)| match &f.default {
                    Some(default) if f.since >= step => default.clone(),
                    _ => v.clone(),
                })
                .collect();
            let _ = writeln!(
                out,
                "{i}other({}, {q}{}{q}{read});",
                write(&older),
                hex(&bytes)
            );
        }
        // Every other length is wrong.
        let _ = writeln!(
            out,
            "{i}cut({q}{}{q}, {}{ends:?}{read});",
            hex(&bytes),
            if language.device { "&" } else { "" }
        );
        for (at, field) in message.fields.iter().enumerate() {
            for bad in bad(schema, field, &field.kind) {
                if bad.only_device && !language.device {
                    continue;
                }
                let mut parts = parts.clone();
                parts[at] = bad.bytes;
                let bytes = [before.clone(), parts.concat()].concat();
                let wrong = if bad.limit { "limit" } else { "malformed" };
                let _ = writeln!(out, "{i}{wrong}({q}{}{q}{read});", hex(&bytes));
            }
        }
    }
    out
}

pub fn rust(schema: &Schema) -> String {
    let language = Language {
        message: |schema, message, values| {
            let mut text = message.name.clone();
            if !values.is_empty() {
                text += " { ";
                for (field, value) in message.fields.iter().zip(values) {
                    let value = rust::value(schema, &field.kind, value);
                    let _ = write!(text, "{}: {value}, ", field.name);
                }
                text += "}";
            }
            match message.class {
                Class::State => format!("Changed {{ revision: {REVISION}, record: {text} }}"),
                Class::Telemetry => {
                    format!("Reading {{ count: {COUNT}, at_ms: {AT_MS}, values: {text} }}")
                }
                _ => text,
            }
        },
        read: |_| String::new(),
        device: true,
        indent: "    ",
        quote: '"',
    };
    // Not every schema needs these two.
    let has = |class| schema.messages.iter().any(|m| m.class == class);
    let changed = if has(Class::State) { "Changed, " } else { "" };
    let reading = if has(Class::Telemetry) {
        "Reading, "
    } else {
        ""
    };
    let mut out = made_from(schema);
    out += "//
// Each message as bytes that auris-schema made without this code, cut at every length, and with
// values that are not allowed.
//
// What a message could be named like has its full path here.
";
    let _ = write!(
        out,
        "
use auris_protocol::{{{changed}Message, Reader, {reading}write}};

use super::messages::*;

const NUMBER: u16 = {NUMBER};
"
    );
    out += r#"
fn bytes(hex: &str) -> &'static [u8] {
    let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    (0..hex.len()).step_by(2).map(byte).collect::<std::vec::Vec<_>>().leak()
}

fn read<M: auris_protocol::Decode<'static>>(
    bytes: &'static [u8],
) -> Result<M, auris_protocol::Wrong> {
    Reader::new(&bytes[auris_protocol::HEADER..]).value()
}

/// The message has exactly these bytes.
fn good<M>(message: M, hex: &str)
where
    M: Message + auris_protocol::Decode<'static> + std::cmp::PartialEq + std::fmt::Debug,
{
    let mut out = [0; 2048];
    assert_eq!(write(NUMBER, &message, &mut out), Some(bytes(hex)), "{message:?}");
    assert!(bytes(hex).len() <= M::MOST);
    other(message, hex);
}

/// These bytes are from another version, and mean this message.
fn other<M>(message: M, hex: &str)
where
    M: auris_protocol::Decode<'static> + std::cmp::PartialEq + std::fmt::Debug,
{
    assert_eq!(read(bytes(hex)), Ok(message), "{hex}");
}

/// Every shorter length is wrong, except these.
fn cut<M: auris_protocol::Decode<'static>>(hex: &str, ends: &[usize]) {
    for end in auris_protocol::HEADER..bytes(hex).len() {
        let wrong = read::<M>(&bytes(hex)[..end]).err();
        assert_eq!(wrong.is_none(), ends.contains(&end), "{hex} up to {end}");
        let short = matches!(wrong, None | Some(auris_protocol::Wrong::Malformed));
        assert!(short, "{hex} up to {end}");
    }
}

fn limit<M: auris_protocol::Decode<'static>>(hex: &str) {
    assert_eq!(read::<M>(bytes(hex)).err(), Some(auris_protocol::Wrong::OutOfRange), "{hex}");
}

fn malformed<M: auris_protocol::Decode<'static>>(hex: &str) {
    assert_eq!(read::<M>(bytes(hex)).err(), Some(auris_protocol::Wrong::Malformed), "{hex}");
}
"#;
    for message in &schema.messages {
        let name = &message.name;
        let own = match message.class {
            Class::State => format!("Changed<{name}>"),
            Class::Telemetry => format!("Reading<{name}>"),
            _ => name.clone(),
        };
        // Only these cannot see from their message which type they read.
        let mut body = tests(schema, message, &language);
        for call in ["cut", "limit", "malformed"] {
            body = body.replace(&format!("    {call}("), &format!("    {call}::<{own}>("));
        }
        let _ = write!(out, "\n#[test]\nfn {}() {{\n{body}}}\n", snake(name));
    }
    // Nor all of these.
    for (call, start) in [("limit", "\nfn limit<"), ("malformed", "\nfn malformed<")] {
        if !out.contains(&format!("    {call}::<")) {
            let from = out.find(start).unwrap_or(0);
            let end = out[from..].find("\n}\n").map_or(from, |end| from + end + 3);
            out.replace_range(from..end, "");
        }
    }
    out
}

/// `SetLight` as `set_light`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (at, c) in name.char_indices() {
        if c.is_ascii_uppercase() && at > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out + "_as_bytes"
}

pub fn dart(schema: &Schema, runtime: &str, messages: &str) -> String {
    let language = Language {
        message: dart::construct,
        read: |message| format!(", {}.read", message.name),
        device: false,
        indent: "  ",
        quote: '\'',
    };
    let mut out = made_from(schema);
    let _ = write!(
        out,
        "//
// Each message as bytes that auris-schema made without this code, cut at every length, changed at
// every byte, and with values that are not allowed. Run it with `dart run --enable-asserts`. It needs no package.

import 'dart:typed_data';

import '{runtime}';
import '{messages}';

const number = {NUMBER};
"
    );
    out += r#"
typedef Read = Message Function(Reader from);

var checks = 0;

void expect(bool right, String text) {
  checks += 1;
  if (!right) throw StateError(text);
}

Uint8List bytes(String hex) => Uint8List.fromList([
      for (var at = 0; at < hex.length; at += 2)
        int.parse(hex.substring(at, at + 2), radix: 16),
    ]);

String hexOf(Uint8List bytes) => [
      for (final byte in bytes) byte.toRadixString(16).padLeft(2, '0'),
    ].join().toUpperCase();

/// The bytes after the header, as a message and as bytes again.
String again(Uint8List bytes, Read read) =>
    hexOf(read(Reader(Uint8List.sublistView(bytes, headerLength))).toBytes(number));

/// The message has exactly these bytes.
void good(Message message, String hex, Read read) {
  expect(hexOf(message.toBytes(number)) == hex, '$message is not $hex');
  other(message, hex, read);
}

/// These bytes are from another version, and mean this message.
void other(Message message, String hex, Read read) {
  expect(again(bytes(hex), read) == hexOf(message.toBytes(number)), hex);
}

/// What is wrong with these bytes, or null.
ProtocolException? wrong(Uint8List bytes, Read read) {
  try {
    again(bytes, read);
    return null;
  } on ProtocolException catch (wrong) {
    return wrong;
  }
}

/// Every other value of every byte is refused, or is a message that can be written again.
void changed(String hex, Read read) {
  for (var at = headerLength; at < hex.length ~/ 2; at += 1) {
    for (var value = 0; value < 256; value += 1) {
      final other = bytes(hex)..[at] = value;
      final Message message;
      try {
        message = read(Reader(Uint8List.sublistView(other, headerLength)));
      } on ProtocolException {
        continue;
      }
      message.toBytes(number);
    }
  }
  checks += 1;
}

/// Every shorter length is wrong, except these.
void cut(String hex, List<int> ends, Read read) {
  for (var end = headerLength; end < hex.length ~/ 2; end += 1) {
    final found = wrong(Uint8List.sublistView(bytes(hex), 0, end), read);
    final right = ends.contains(end) ? null : ProtocolException.malformed;
    expect(found == right, '$hex up to $end');
  }
  changed(hex, read);
}

void limit(String hex, Read read) {
  expect(wrong(bytes(hex), read) == ProtocolException.outOfRange, hex);
}

void malformed(String hex, Read read) {
  expect(wrong(bytes(hex), read) == ProtocolException.malformed, hex);
}

void main() {
  // An item of bytes that is no byte is not cut to one.
  for (final item in [-1, 256]) {
    ProtocolException? found;
    try {
      Writer().bytes([0, item]);
    } on ProtocolException catch (wrong) {
      found = wrong;
    }
    expect(found == ProtocolException.outOfRange, 'the byte $item');
  }
"#;
    for message in &schema.messages {
        out += &tests(schema, message, &language);
    }
    out += "  print('$checks checks passed');\n}\n";
    out
}
