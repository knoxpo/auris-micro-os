fn main() {
    // The radio package brings its own script.
    println!("cargo:rustc-link-arg-bins=-Tauris-kernel.x");
}
