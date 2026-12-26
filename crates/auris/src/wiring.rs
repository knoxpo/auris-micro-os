//! What the fields of the board module are. Each holds what a driver will need: pins and
//! settings. The pins have the traits of [`embedded_hal`](crate::embedded_hal).

pub use auris_start_esp32::wiring::{Input, Output, Pull};
/// Only for the code that `board!` makes. It takes any pin by its number, unchecked against the
/// board file.
#[doc(hidden)]
pub use auris_start_esp32::wiring::{Pin as __Pin, pin as __pin};

/// A pin that waits for the driver of its bus or of the ADC. A program cannot use it directly,
/// and there is only one of it.
#[derive(Debug)]
pub struct WiredPin(__Pin);

impl WiredPin {
    /// Only for the code that `board!` makes.
    #[doc(hidden)]
    pub const fn __new(pin: __Pin) -> Self {
        Self(pin)
    }

    /// The GPIO number, for messages.
    pub const fn number(&self) -> u8 {
        self.0.number()
    }
}

/// A bus, for the I2C driver of the chip.
#[derive(Debug)]
pub struct I2cBus {
    /// Which of the chip's I2C units.
    pub number: u8,
    pub sda: WiredPin,
    pub scl: WiredPin,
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
    pub input: WiredPin,
}
