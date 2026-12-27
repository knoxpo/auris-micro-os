fn main() {
    for script in ["kernel", "radio"] {
        println!("cargo:rustc-link-arg-bins=-Tauris-{script}.x");
    }
}
