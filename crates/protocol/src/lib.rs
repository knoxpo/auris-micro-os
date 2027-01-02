//! The Auris Device Protocol, between a device and an app. It has these parts, and each can be used
//! without the ones after it:
//!
//! - [`Reader`] and [`Writer`] put values into bytes.
//! - [`Header`], [`Message`] and the messages in [`auris`] are what both sides say. A product adds
//!   its own from a schema, with the `auris-schema` tool.
//! - [`Frames`] and [`Joiner`] cut a message into pieces that fit into one Bluetooth write or
//!   notification, and put them together again.
//! - [`Connection`] checks each request of one phone, and sees to it that each gets one answer.
//! - [`State`] knows what the device is now, and brings each phone up to date.
//! - [`Readings`] is the queue of telemetry.
//! - [`Leases`] says which phone may steer.
//!
//! **A phone that has proved nothing gets nothing** but Welcome, the parts of its proof and refusals. The proof is
//! that of the label code, or of the key that a phone got from it. `auris-pairing` checks both, and only that fills a
//! [`Verified`]. With it, [`Connection::proved`] gives the phone its role, and from then on every message is sealed with
//! `auris-seal`. **No outside expert has reviewed any of this**, so do not rely on it.
//!
//! Nothing here allocates, waits, or knows Bluetooth. docs/connect-messages.md describes the use, and
//! proposals/connect-protocol.md the bytes.
// The tests are a part of this package, because only they may give a phone a role.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

// The generated code names this package, also inside it.
extern crate self as auris_protocol;

#[rustfmt::skip]
pub mod auris;
mod connection;
mod frame;
mod lease;
mod message;
mod proof;
mod state;
mod telemetry;
#[cfg(test)]
mod tests;
mod wire;

pub use auris_seal::Characteristic;
pub use connection::{
    Answer, Broken, Connection, NotSent, Received, SEAL_END, SEAL_START, Ticket, Why,
};
pub use frame::{Frames, Joiner, MAX_FRAME, Refusal};
pub use lease::{End, EndedBy, Leases};
pub use message::{
    Changed, HEADER, Header, Message, Reading, Record, Requests, Rule, Telemetry, write,
};
pub use proof::Verified;
pub use state::{Records, State};
pub use telemetry::Readings;
pub use wire::{Decode, Encode, Reader, Writer, Wrong};

/// The format of the generated code. A file from another version of the tool does not compile.
pub const GENERATED: u32 = 2;

/// The limits of the proposal for the profile `micro`. The `auris-schema` tool checks a schema
/// against them. Sizes are those of whole messages, with their header.
pub mod limits {
    /// Phones connected at once.
    pub const PHONES: usize = 2;
    /// The largest message, each way.
    pub const MESSAGE: usize = 512;
    /// What sealing a message may add to it. So no message is larger than `MESSAGE - SEAL`.
    pub const SEAL: usize = 24;
    /// The largest Hello, with its header. Today it has 10 bytes, and a later minor version may add fields.
    pub const HELLO: usize = 64;
    pub const COMMAND: usize = 128;
    pub const TELEMETRY: usize = 64;
    /// Readings of telemetry that wait.
    pub const READINGS: usize = 8;
    /// Kinds of state records.
    pub const RECORDS: usize = 16;
    /// All state records together, only their fields.
    pub const RECORD_BYTES: usize = 256;
    /// Requests of one phone that wait for their reply.
    pub const OPEN: usize = 4;
    /// How long a phone waits after `Busy`, if the program knows nothing better.
    pub const BUSY_MS: u32 = 100;
    /// The longest time between two frames of a message.
    pub const FRAME_MS: u32 = 5_000;
    /// How long a phone has to encrypt the connection. Whoever has a clock and the connection measures this
    /// and the next three, and disconnects the phone. This package does not.
    pub const ENCRYPTION_MS: u32 = 30_000;
    /// From then on to Hello.
    pub const HELLO_MS: u32 = 5_000;
    /// From Welcome to the end of the proof.
    pub const PROOF_MS: u32 = 60_000;
    /// How long a frame for the phone may wait until it can be sent.
    pub const SEND_MS: u32 = 5_000;
    /// The longest time of a lease.
    pub const LEASE_MS: u16 = 10_000;
    /// How much longer than it was told a phone may take to ask again for a lease, before another one gets it.
    pub const TURN_MS: u32 = 2_000;
}
