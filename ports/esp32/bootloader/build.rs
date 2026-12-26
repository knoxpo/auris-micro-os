fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{dir}/boot.x");
    println!("cargo:rerun-if-changed=boot.x");
}
