fn main() {
    println!("cargo:rustc-link-arg-bins=-Tauris-kernel.x");
    println!("cargo:rerun-if-env-changed=AURIS_BUILD_ID");
}
