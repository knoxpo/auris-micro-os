//! Will implement `esp-radio-rtos-driver` on the Auris kernel (PRD 6.4, milestone M2).
//! For now it only keeps the pinned radio crates compiling together.
#![no_std]

pub use esp_radio;
pub use esp_radio_rtos_driver;
pub use trouble_host;
