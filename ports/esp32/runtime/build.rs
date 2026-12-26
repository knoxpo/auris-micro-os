fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-search={here}");
    for script in ["memory", "sections", "runtime"] {
        println!("cargo:rerun-if-changed=auris-{script}.x");
    }
}
