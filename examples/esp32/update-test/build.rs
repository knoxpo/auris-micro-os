//! Linker settings, and the public key that may sign updates. `AURIS_UPDATE_KEY` names its file.
//! Without it the program takes no update, because zeros are no key.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rustc-link-arg-bins=-nostartfiles");
    println!("cargo:rustc-link-arg-bins=-Tauris-kernel.x");
    println!("cargo:rerun-if-env-changed=AURIS_UPDATE_KEY");
    let key = match env::var("AURIS_UPDATE_KEY") {
        Ok(file) => {
            println!("cargo:rerun-if-changed={file}");
            fs::read(&file).unwrap_or_else(|e| panic!("could not read {file}: {e}"))
        }
        Err(_) => vec![0; 65],
    };
    let out = env::var("OUT_DIR").expect("Cargo sets it");
    fs::write(Path::new(&out).join("key.pub"), key).expect("the folder is there");
}
