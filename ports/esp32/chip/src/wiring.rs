//! Pins for the board module, which has checked their numbers before.

use crate::pin::Pin;

/// For numbers that the board check accepted. In a constant, a wrong one does not compile.
///
/// # Panics
/// If programs cannot use this pin.
pub const fn pin(number: u8) -> Pin {
    match Pin::new(number) {
        Some(pin) => pin,
        None => panic!("programs cannot use this pin"),
    }
}
