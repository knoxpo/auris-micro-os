//! The board's serial port at 115200 baud. Every system has its own way to set it up and to move
//! the two lines that reset the chip.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{Serial, has_no_lines, on_ctrl_c};
#[cfg(windows)]
pub use windows::{Serial, has_no_lines, on_ctrl_c};
