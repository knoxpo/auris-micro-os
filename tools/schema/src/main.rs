//! Checks schemas and makes code from them.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use auris_schema::{Code, Schema, code, compare, read, read_auris};

const HELP: &str = "\
Checks the schema of messages between a device and an app, and makes code from it

Usage:
  auris-schema check <messages.toml> [<released.toml>]
      Checks a schema. With the released one, also whether the version fits the changes
  auris-schema generate <messages.toml> <folder> [<path of auris_protocol.dart>]
      Writes messages.rs, messages.dart, and a test for each
  auris-schema auris [--check]
      Makes the messages of Auris itself again, in this repository, and those of its tests.
      With --check it changes nothing, and fails if a file is old";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["check", file] => open(file, false).map(|_| ()),
        ["check", file, released] => check(file, released),
        ["generate", file, folder] => generate(file, folder, "auris_protocol.dart"),
        ["generate", file, folder, runtime] => generate(file, folder, runtime),
        ["auris"] => auris(true),
        ["auris", "--check"] => auris(false),
        _ => Err(HELP.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(text) => {
            eprintln!("{text}");
            ExitCode::FAILURE
        }
    }
}

fn open(file: &str, auris: bool) -> Result<Schema, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let read = if auris { read_auris } else { read };
    read(file, &text).map_err(|problem| problem.to_string())
}

fn check(file: &str, released: &str) -> Result<(), String> {
    let problems = compare(&open(released, false)?, &open(file, false)?);
    if problems.is_empty() {
        return Ok(());
    }
    Err(auris_board::lines(&problems))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn generate(file: &str, folder: &str, runtime: &str) -> Result<(), String> {
    let code = code(&open(file, false)?, runtime, "messages.dart");
    let folder = Path::new(folder);
    write(&folder.join("messages.rs"), &code.rust)?;
    write(&folder.join("messages_test.rs"), &code.rust_test)?;
    write(&folder.join("messages.dart"), &code.dart)?;
    write(&folder.join("messages_test.dart"), &code.dart_test)
}

/// The files of this repository that come from a schema.
fn auris(change: bool) -> Result<(), String> {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/protocol");
    let read = |file: &str, auris| open(&crate_folder.join(file).to_string_lossy(), auris);
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let Code {
        rust,
        rust_test,
        dart,
        dart_test,
    } = code(
        &read("messages.toml", true)?,
        "auris_protocol.dart",
        "auris_messages.dart",
    );
    files.extend([
        ("src/auris.rs".into(), rust),
        ("tests/auris/messages_test.rs".into(), rust_test),
        ("dart/auris_messages.dart".into(), dart),
        ("dart/auris_messages_test.dart".into(), dart_test),
    ]);
    for name in ["lamp", "everything", "fan"] {
        let folder = Path::new("tests").join(name);
        let schema = read(&format!("tests/{name}/messages.toml"), false)?;
        let code = code(&schema, "../../dart/auris_protocol.dart", "messages.dart");
        files.extend([
            (folder.join("messages.rs"), code.rust),
            (folder.join("messages_test.rs"), code.rust_test),
            (folder.join("messages.dart"), code.dart),
            (folder.join("messages_test.dart"), code.dart_test),
        ]);
    }
    for (file, text) in files {
        let path = crate_folder.join(&file);
        if change {
            write(&path, &text)?;
        } else if fs::read_to_string(&path).ok().as_ref() != Some(&text) {
            return Err(format!(
                "crates/protocol/{} does not fit its schema. Run `cargo run -p auris-schema -- auris`",
                file.display()
            ));
        }
    }
    Ok(())
}
