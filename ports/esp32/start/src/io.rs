//! What the board module needs from UART, SPI, PWM, pulse capture and 1-Wire, as `wiring` has it for
//! the older drivers. Each driver has its own file.

pub mod bits;
pub mod one_wire;
pub mod pulse;
pub mod pwm;
pub mod spi;
pub mod uart;
