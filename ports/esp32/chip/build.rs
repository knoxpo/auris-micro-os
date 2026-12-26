//! Stops a build without optimisation. `src/flash.rs` turns the cache off, and without
//! optimisation the compiler then calls helpers of `core` that are in flash.
use std::env::var;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let on_chip = var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("xtensa");
    if on_chip && var("OPT_LEVEL").as_deref() == Ok("0") {
        println!(
            "cargo::error=Auris does not run without optimisation. Build with --release, or set opt-level = \"s\" under [profile.dev] in Cargo.toml"
        );
    }
}
