//! Linker settings, for the program and for `tests/` and `benches/`. The auris package brings the script.
fn main() {
    println!("cargo:rustc-link-arg=-nostartfiles");
    println!("cargo:rustc-link-arg=-Tauris-kernel.x");
}
