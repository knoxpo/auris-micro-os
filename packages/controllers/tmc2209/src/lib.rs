//! TMC2209 STEP/DIR with optional register configuration over UART.
//! DIAG is active high. A DIAG event alone does not identify its cause.
#![no_std]
#![forbid(unsafe_code)]
pub type Controller<O, I> = auris_controller_io::StepDir<O, I, true, 0>;

mod uart;
pub use uart::{Current, Diagnostics, Uart};
