//! See `auris::board!`.

use std::{env, path::Path};

use auris_board::SETTINGS;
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

fn module() -> Result<String, String> {
    let folder = env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?;
    let folder = Path::new(&folder);
    let project = auris_board::read(folder).map_err(|r| auris_board::lines(&r.problems))?;
    // Tells Cargo to compile the program again when one of the files changes. The linker drops
    // the contents.
    let watched = [SETTINGS, &project.board_file].map(|file| {
        let file = folder.join(file).display().to_string();
        format!("const _: &[u8] = ::core::include_bytes!({file:?});\n")
    });
    Ok(format!(
        "mod board {{\n{}{}}}",
        watched.concat(),
        project.module()
    ))
}
