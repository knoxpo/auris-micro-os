fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // Here too, because Cargo reads .cargo/config.toml only when started in this repository.
    println!("cargo:rustc-link-arg-bins=-nostartfiles");
    println!("cargo:rustc-link-arg-bins=-T{dir}/boot.x");
    println!("cargo:rerun-if-changed=boot.x");
}
