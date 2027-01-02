//! Reads the schema of a product's messages, refuses a wrong one, and makes the Rust code of the
//! device, the Dart code of the app, and test messages for both. docs/connect-messages.md describes
//! the format.
//!
//! The same schema always gives the same files, byte for byte.

mod compare;
mod dart;
mod rust;
mod samples;
mod schema;

pub use auris_board::Problem;
pub use compare::compare;
pub use schema::{Schema, read, read_auris};

/// The files made from one schema.
pub struct Code {
    pub rust: String,
    pub rust_test: String,
    pub dart: String,
    pub dart_test: String,
}

/// `runtime` is what the Dart code imports, such as `auris_protocol.dart`, and `messages` the name of
/// the Dart file with the messages, for its test.
pub fn code(schema: &Schema, runtime: &str, messages: &str) -> Code {
    Code {
        rust: rust::code(schema),
        rust_test: samples::rust(schema),
        dart: dart::code(schema, runtime),
        dart_test: samples::dart(schema, runtime, messages),
    }
}

/// `fade_ms` as `FadeMs`.
fn upper(name: &str) -> String {
    let parts = name.split('_').map(|part| {
        let (first, rest) = part.split_at(part.len().min(1));
        first.to_uppercase() + rest
    });
    parts.collect()
}

/// `fade_ms` or `FadeMs` as `fadeMs`.
fn lower(name: &str) -> String {
    let name = upper(name);
    let (first, rest) = name.split_at(1);
    first.to_lowercase() + rest
}

/// The first line of every file.
fn made_from(schema: &Schema) -> String {
    let [major, minor] = schema.version;
    format!(
        "// Made by auris-schema from the schema {} {major}.{minor}. Change that file, not this one.\n",
        schema.name
    )
}
