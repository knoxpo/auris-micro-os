fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-search={here}");
    // Every program with this package gets the script. The linker takes it as a library, and reads
    // that it is none, so it needs no setting in the build script of the program.
    // The tests on this computer have another linker, and need no names from the ROM.
    if std::env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "xtensa" {
        println!("cargo:rustc-link-lib=dylib:+verbatim=auris-radio.x");
    }
    println!("cargo:rerun-if-changed=auris-radio.x");
}
