//! What goes over a serial line that programs also print text on.
//!
//! [`encode`] and [`Receiver`] put a message into a frame that text and noise cannot pass for. What
//! the messages say is up to the packages that use this one.
#![no_std]
#![forbid(unsafe_code)]

mod frame;

pub use frame::{Frame, NoRoom, Receiver, Writer, encode, room};
