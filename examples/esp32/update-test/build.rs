//! Linker settings, and the public keys that may sign updates and sign in to the shell. `AURIS_UPDATE_KEY` and
//! `AURIS_SHELL_KEY` name their files. Without one, zeros take its place, and they are no key.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rustc-link-arg-bins=-nostartfiles");
    println!("cargo:rustc-link-arg-bins=-Tauris-kernel.x");
    key("AURIS_UPDATE_KEY", "key.pub");
    key("AURIS_SHELL_KEY", "shell-key.pub");
}

fn key(name: &str, to: &str) {
    println!("cargo:rerun-if-env-changed={name}");
    let key = match env::var(name) {
        Ok(file) => {
            println!("cargo:rerun-if-changed={file}");
            fs::read(&file).unwrap_or_else(|e| panic!("could not read {file}: {e}"))
        }
        Err(_) => vec![0; 65],
    };
    let out = env::var("OUT_DIR").expect("Cargo sets it");
    fs::write(Path::new(&out).join(to), key).expect("the folder is there");
}
