//! Bits as long and short pulses on one pin, without a pause, for a strip of LEDs. I2S1 sends them, and a
//! program has one such output.
//!
//! The I2S shifts out words of 32 bits, one bit each 312.5 ns, and its DMA gets them from a ring of four
//! pieces in RAM. While three are read, an interrupt fills the fourth. So 300 LEDs need no buffer of 3600
//! bytes, and a fill may come 520 us late before the DMA could read old words. If one is later than that, it
//! ends the frame at once.
//!
//! The pin belongs to the I2S only during a frame. Before and after that it is an ordinary output that is
//! low, so the level of the I2S at rest does not matter.
//!
//! Source: ESP32 Technical Reference Manual 5.9, section 2.3.2 for the list of the DMA, chapter 22 for the
//! I2S, and table 6.9-1 for its signal.

mod stream;

pub use stream::Stream;

#[cfg(target_arch = "xtensa")]
mod registers;
#[cfg(target_arch = "xtensa")]
pub use registers::{BitLine, End, SOURCE, on_interrupt};
