//! Brings a signed update to a device over a serial line that programs also print text on.
//!
//! Both sides use this package: the `auris` command asks, and [`Service`] answers on the device.
//! It has three parts, and each can be used without the ones after it:
//!
//! - [`Request`] and [`Reply`] are the messages. They do not care what carries them.
//! - [`encode`] and [`Receiver`] put a message into a frame that text and noise cannot pass for.
//! - [`Service`] gives the messages to `auris-ota`, which checks and writes the update.
//!
//! The computer sends one request and waits for its reply. If none comes, it sends the same
//! request again. Each one says what it is about, so the device can get it twice, late or not at
//! all: a part that is not the next one is not written, and the reply says which one is.
//!
//! The device never waits here, and holds one frame of fixed size at most. Nothing here decides
//! what may be installed. That is the signature check in `auris-ota`.
#![no_std]
#![forbid(unsafe_code)]

mod frame;
mod message;
mod service;

pub use frame::{NoRoom, Receiver, Writer, encode, room};
pub use message::{MAX_PART, MAX_PRODUCT, Reason, Reply, Request, State};
pub use service::{BUFFER, PART, Service};

/// Names a release in the messages that follow its offer. It protects nothing. It only keeps a
/// late part of one release out of another.
pub fn release_id(manifest: &[u8]) -> u32 {
    auris_boot::crc32(manifest)
}
