//! See `auris::board!`, `auris::storage!`, `#[auris::main]`, `#[auris::thread]`, `#[auris::task]`, `#[auris::command]`,
//! `#[auris::kept]` and `auris::log`.

mod command;
mod entry;
mod kept;
mod log;

use std::{env, path::Path};

use auris_board::Project;
use proc_macro::TokenStream;

/// Described in the `auris` package, which passes it on.
#[proc_macro]
pub fn board(input: TokenStream) -> TokenStream {
    match input.is_empty() {
        true => module("board", |project| Ok(project.module())),
        false => error("board! takes nothing. The board is in auris.toml"),
    }
}

/// Described in the `auris` package, which passes it on with its feature `storage`.
#[proc_macro]
pub fn storage(input: TokenStream) -> TokenStream {
    match input.is_empty() {
        true => module("storage", |project| project.storage.module()),
        false => error("storage! takes nothing. The volumes are in auris.toml"),
    }
}

/// Described in the `auris` package, which passes it on.
#[proc_macro_attribute]
pub fn main(settings: TokenStream, item: TokenStream) -> TokenStream {
    entry::expand(entry::Decorator::Main, settings.into(), item.into()).into()
}

/// Described in the `auris` package, which passes it on.
#[proc_macro_attribute]
pub fn thread(settings: TokenStream, item: TokenStream) -> TokenStream {
    entry::expand(entry::Decorator::Thread, settings.into(), item.into()).into()
}

/// Described in the `auris` package, which passes it on with its feature `async`.
#[proc_macro_attribute]
pub fn task(settings: TokenStream, item: TokenStream) -> TokenStream {
    let mut task = TokenStream::from(entry::task(settings.into()));
    task.extend(item);
    task
}

/// Described in the `auris` package, which passes it on with its feature `sleep`.
#[proc_macro_attribute]
pub fn kept(settings: TokenStream, item: TokenStream) -> TokenStream {
    kept::attribute(settings.into(), item.into()).into()
}

/// Described in the `auris` package, which passes it on with its feature `sleep`.
#[proc_macro_derive(Kept)]
pub fn derive_kept(item: TokenStream) -> TokenStream {
    kept::derive(item.into()).into()
}

/// Described in the module `log` of the `auris` package.
#[proc_macro]
pub fn log_error(input: TokenStream) -> TokenStream {
    log::expand("Error", input.into()).into()
}

/// Described in the module `log` of the `auris` package.
#[proc_macro]
pub fn log_warn(input: TokenStream) -> TokenStream {
    log::expand("Warn", input.into()).into()
}

/// Described in the module `log` of the `auris` package.
#[proc_macro]
pub fn log_info(input: TokenStream) -> TokenStream {
    log::expand("Info", input.into()).into()
}

/// Described in the module `log` of the `auris` package.
#[proc_macro]
pub fn log_debug(input: TokenStream) -> TokenStream {
    log::expand("Debug", input.into()).into()
}

/// Described in the `auris` package, which passes it on with its feature `shell`.
#[proc_macro_attribute]
pub fn command(settings: TokenStream, item: TokenStream) -> TokenStream {
    command::expand(settings.into(), item.into()).into()
}

fn error(text: &str) -> TokenStream {
    let code = format!("::core::compile_error!({text:?});");
    code.parse().expect("a message in quotes is valid Rust")
}

/// A module of the program, which is compiled again when one of the files of the project changes.
fn module(name: &str, code: fn(&Project) -> Result<String, String>) -> TokenStream {
    let code = (|| -> Result<String, String> {
        let folder = env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?;
        let folder = Path::new(&folder);
        let project = auris_board::read(folder).map_err(|r| auris_board::lines(&r.problems))?;
        // Tells Cargo about the files. The linker drops the contents.
        let watched = project.files.iter().map(|file| {
            let file = folder.join(file).display().to_string();
            format!("const _: &[u8] = ::core::include_bytes!({file:?});\n")
        });
        let watched = watched.collect::<String>();
        Ok(format!("mod {name} {{\n{watched}{}}}", code(&project)?))
    })();
    match code {
        Ok(code) => code.parse().expect("the module is valid Rust"),
        Err(text) => error(&text),
    }
}
