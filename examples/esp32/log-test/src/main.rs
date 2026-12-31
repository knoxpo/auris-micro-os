//! Writes log messages from threads and an interrupt handler, too many at once, and right before a panic, with
//! text on the same line. `scripts/log_test.sh` compares what `auris monitor` shows with what was written.
#![no_std]
#![no_main]

#[cfg(not(feature = "test"))]
mod cost;
#[cfg(feature = "test")]
mod test;
