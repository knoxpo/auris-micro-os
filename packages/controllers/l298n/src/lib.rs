//! One L298N channel. A low enable disconnects the selected outputs.
#![no_std]
#![forbid(unsafe_code)]
pub type Controller<O, P, I> = auris_controller_io::Bridge<O, P, I, false>;
