//! The phone side of Auris Connect, **for tests only**. The tests with a simulated radio use it, and so does the program
//! `auris-phone`, which plays the phone against a real ESP32. It is no app, and no part of a product.
//!
//! - [`label`] is the proof with the label code, and [`known`] that of a phone that comes back. They share no code with
//!   the device.
//! - [`Talk`] has the messages of one connection. Whatever carries the frames is a [`Link`].
//! - [`story`] is what the phone does in a test, and [`bridge::Bridge`] the way to the radio.
//! - [`lines`] is the text between `auris-phone` and the program that has the radio.
//!
//! **No outside expert has reviewed the pairing or the sealing, and nobody should rely on this side of it either.**
#![forbid(unsafe_code)]
// So that a build for a chip shows only the message below.
#![cfg_attr(target_os = "none", no_std)]

#[cfg(target_os = "none")]
compile_error!(
    "auris-phone plays a phone in tests on a computer. No program for a device may have it"
);

#[cfg(not(target_os = "none"))]
pub mod bridge;
#[cfg(not(target_os = "none"))]
pub mod known;
#[cfg(not(target_os = "none"))]
pub mod label;
#[cfg(not(target_os = "none"))]
pub mod lines;
#[cfg(not(target_os = "none"))]
pub mod story;
#[cfg(not(target_os = "none"))]
mod talk;

#[cfg(not(target_os = "none"))]
pub use talk::{Link, No, Talk, Value};
