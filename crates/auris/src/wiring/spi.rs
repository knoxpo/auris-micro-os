//! The types of the board module for SPI2 and SPI3.

/// Only for the code that `board!` makes.
#[doc(hidden)]
pub use auris_start_esp32::io::spi::spi_bus as __spi_bus;
pub use auris_start_esp32::io::spi::{SpiBus, SpiDevice, SpiError, ThreadSpi};
