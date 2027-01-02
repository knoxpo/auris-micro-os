//! See `auris::board!`, `#[auris::main]`, `#[auris::thread]`, `#[auris::task]`, `#[auris::command]`,
//! `#[auris::kept]`, `auris::log`, and in `auris::bluetooth`, `#[device]` and `#[service]`.

mod bluetooth;
mod command;
mod entry;
mod kept;
mod log;

use std::{env, path::Path};

use proc_macro::TokenStream;

/// Described in the `auris` package, which passes it on.
#[proc_macro]
pub fn board(input: TokenStream) -> TokenStream {
    let code = if input.is_empty() {
        module()
    } else {
        Err("board! takes nothing. The board is in auris.toml".into())
    };
    let code = code.unwrap_or_else(|error| format!("::core::compile_error!({error:?});"));
    code.parse().expect("the board module is valid Rust")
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

/// Described in the `auris` package, which passes it on as `auris::bluetooth::device`.
#[proc_macro_attribute]
pub fn bluetooth_device(settings: TokenStream, item: TokenStream) -> TokenStream {
    bluetooth::expand(bluetooth::Decorator::Device, settings.into(), item.into()).into()
}

/// Described in the `auris` package, which passes it on as `auris::bluetooth::service`.
#[proc_macro_attribute]
pub fn bluetooth_service(settings: TokenStream, item: TokenStream) -> TokenStream {
    bluetooth::expand(bluetooth::Decorator::Service, settings.into(), item.into()).into()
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

fn module() -> Result<String, String> {
    let folder = env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?;
    let folder = Path::new(&folder);
    let project = auris_board::read(folder).map_err(|r| auris_board::lines(&r.problems))?;
    // Tells Cargo to compile the program again when one of the files changes. The linker drops
    // the contents.
    let watched = project.files.iter().map(|file| {
        let file = folder.join(file).display().to_string();
        format!("const _: &[u8] = ::core::include_bytes!({file:?});\n")
    });
    Ok(format!(
        "mod board {{\n{}{}}}",
        watched.collect::<String>(),
        project.module()
    ))
}
