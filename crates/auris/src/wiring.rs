//! What the fields of the board module are: pins and buses with the traits of
//! [`embedded_hal`](crate::embedded_hal), and settings.

pub use auris_start_esp32::wiring::{
    AnalogError, AnalogPin, I2cBus, I2cError, Input, Output, Pull, ThreadBus,
};
/// Only for the code that `board!` makes. They take any pin by its number, unchecked against the
/// board file.
#[doc(hidden)]
pub use auris_start_esp32::wiring::{i2c_bus as __i2c_bus, pin as __pin};

/// A device on a bus. Other devices can be on the same bus, also in other threads:
///
/// ```ignore
/// let mut i2c = board.level.bus.in_thread(&cx);
/// i2c.write(board.level.address, &[0])?;
/// ```
#[derive(Debug)]
pub struct I2cDevice {
    pub bus: I2cBus,
    pub address: u8,
}

#[derive(Debug)]
pub struct Button {
    pub input: Input,
    /// Pressed means low.
    pub active_low: bool,
    pub debounce_ms: u32,
    /// Should wake the chip from sleep.
    pub wake: bool,
    /// May use the one edge interrupt of its group of pins.
    pub edge_interrupt: bool,
}

/// Something that is on or off, such as a light. It is off at first.
#[derive(Debug)]
pub struct Switch {
    pub output: Output,
    /// On means low.
    pub active_low: bool,
}

/// A voltage.
#[derive(Debug)]
pub struct AnalogInput {
    pub input: AnalogPin,
}
