//! Auris Micro OS kernel. Hardware-independent, so it also builds and tests on the host.
#![no_std]

pub const NAME: &str = "Auris Micro OS";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn reports_the_crate_version() {
        assert_eq!(super::VERSION, "0.0.0");
    }
}
