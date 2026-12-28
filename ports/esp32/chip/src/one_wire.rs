//! 1-Wire, with a sender and a receiver of [`rmt`](crate::rmt) on one pin.
//!
//! Not built yet. The design is in proposals/io-drivers.md.

use crate::rmt;

/// How many buses there can be at once.
pub const BUSES: u8 = rmt::ONE_WIRE.len() as u8;
