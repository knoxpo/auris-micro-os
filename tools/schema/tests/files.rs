//! The files in this repository that come from a schema.

use std::process::Command;
use std::{fs, path::Path};

use auris_schema::{Code, code, read, read_auris};

fn protocol(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/protocol");
    fs::read_to_string(path.join(file)).unwrap()
}

#[test]
fn they_fit_their_schemas() {
    let tool = env!("CARGO_BIN_EXE_auris-schema");
    let output = Command::new(tool).args(["auris", "--check"]).output();
    let output = output.unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}");
}

fn both(text: &str, auris: bool) -> [Code; 2] {
    [(), ()].map(|()| {
        let read = if auris { read_auris } else { read };
        code(&read("a.toml", text).unwrap(), "p.dart", "m.dart")
    })
}

#[test]
fn the_same_schema_gives_the_same_files() {
    for (file, auris) in [
        ("messages.toml", true),
        ("tests/lamp/messages.toml", false),
        ("tests/everything/messages.toml", false),
        ("tests/fan/messages.toml", false),
    ] {
        let [first, second] = both(&protocol(file), auris);
        assert_eq!(first.rust, second.rust);
        assert_eq!(first.rust_test, second.rust_test);
        assert_eq!(first.dart, second.dart);
        assert_eq!(first.dart_test, second.dart_test);
        // The name of the file is not in them, since it may be a path of one computer.
        assert!(!first.rust.contains("a.toml") && !first.dart.contains("a.toml"));
    }
}

#[test]
fn a_schema_without_messages_gives_code() {
    let text = "schema = 1\nname = \"bare\"\nversion = [0, 0]\n";
    let [code, _] = both(text, false);
    assert!(code.rust.contains("pub enum Command {\n}"));
    assert!(!code.dart.contains("class "));
}

/// Dart is not installed where these tests run, so nothing here compiles it. This only finds what a
/// reader of the file would trip over first: text without an end, wrong brackets, foreign packages.
#[test]
fn the_dart_files_are_whole() {
    for file in [
        "dart/auris_protocol.dart",
        "dart/auris_messages.dart",
        "dart/auris_messages_test.dart",
        "tests/lamp/messages.dart",
        "tests/lamp/messages_test.dart",
        "tests/everything/messages.dart",
        "tests/everything/messages_test.dart",
        "tests/fan/messages.dart",
        "tests/fan/messages_test.dart",
    ] {
        let text = protocol(file);
        for line in text.lines().filter(|l| l.starts_with("import ")) {
            let path = line.split('\'').nth(1).unwrap();
            let own = path.starts_with("dart:") || !path.contains(':');
            let end = line.rsplit('\'').next().unwrap();
            let whole = [";", " as $convert;"].contains(&end);
            assert!(own && whole, "{file}: {line}");
        }
        let mut open = Vec::new();
        for (at, line) in text.lines().enumerate() {
            let place = format!("{file}:{}: {line}", at + 1);
            let mut quote = None;
            let mut chars = line.chars().peekable();
            while let Some(c) = chars.next() {
                match (quote, c) {
                    (Some(_), '\\') => drop(chars.next()),
                    (Some(end), c) if c == end => quote = None,
                    (Some(_), _) => {}
                    (None, '/') if chars.peek() == Some(&'/') => break,
                    (None, '\'' | '"') => quote = Some(c),
                    (None, '(' | '[' | '{') => open.push(c),
                    (None, ')' | ']' | '}') => {
                        let wanted = match c {
                            ')' => '(',
                            ']' => '[',
                            _ => '{',
                        };
                        assert_eq!(open.pop(), Some(wanted), "{place}");
                    }
                    _ => {}
                }
            }
            assert_eq!(quote, None, "{place}");
        }
        assert!(open.is_empty(), "{file}: {open:?}");
    }
}
