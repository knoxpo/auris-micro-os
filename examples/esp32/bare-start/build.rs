fn main() {
    println!("cargo:rustc-link-arg-bins=-Tauris-runtime.x");
    // Where to write the link map. scripts/own_code.sh asks for one.
    println!("cargo:rerun-if-env-changed=AURIS_LINK_MAP");
    if let Ok(map) = std::env::var("AURIS_LINK_MAP") {
        println!("cargo:rustc-link-arg-bins=-Wl,-Map={map}");
    }
}
