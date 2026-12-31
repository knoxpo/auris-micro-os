//! What goes over a serial line that programs also print text on.
//!
//! [`encode`] and [`Receiver`] put a message into a frame that text and noise cannot pass for. What
//! the messages say is up to the packages that use this one.
//!
//! A [`Reader`] also hands out the text around the frames. Only one thread reads the line, because two
//! would take bytes from each other.
#![no_std]
#![forbid(unsafe_code)]

mod frame;
mod reader;

pub use frame::{Frame, NoRoom, Receiver, Writer, encode, room};
pub use reader::{Input, Reader};
