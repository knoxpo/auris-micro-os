//! What the fields of the board module are. Each holds what a driver will need: pins and
//! settings. The pins have the traits of [`embedded_hal`](crate::embedded_hal).

pub use auris_start_esp32::wiring::{Input, Output, Pin, Pull, pin};

/// A bus, for the I2C driver of the chip.
#[derive(Debug)]
pub struct I2cBus {
    /// Which of the chip's I2C units.
    pub number: u8,
    pub sda: Pin,
    pub scl: Pin,
    pub frequency_hz: u32,
}

/// A device on a bus. The bus has its own field in the board module.
#[derive(Debug)]
pub struct I2cDevice {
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

/// A voltage, for the ADC driver of the chip.
#[derive(Debug)]
pub struct AnalogInput {
    pub input: Pin,
}
