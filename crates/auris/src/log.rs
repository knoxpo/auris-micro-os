//! Log messages that are short on the cable, with the feature `log`. The device sends a number and the
//! values, and `auris monitor` puts them into the text, which stays on the computer. In a plain serial
//! terminal they are odd characters. [`println!`](crate::println) is for that.
//!
//! A thread of the program has to send them:
//!
//! ```ignore
//! use auris::{ThreadCx, log};
//!
//! #[auris::thread(priority = 2, stack = log::STACK)]
//! fn logs(cx: ThreadCx) -> ! {
//!     log::over_cable(cx)
//! }
//! ```
//!
//! Then every thread and interrupt handler can write one:
//!
//! ```
//! # let (tank, degrees, volts) = (2u8, 61i32, 3.71f32);
//! auris::log::warn!("tank {} is at {} C", tank, degrees);
//! auris::log::info!("tank {tank} is at {degrees} C, with {:.2} V", volts);
//! ```
//!
//! **Logging never waits.** A message that has no room is dropped, and `auris monitor` shows how many got lost.
//!
//! Values are whole numbers up to 64 bits, `bool`, `f32` and `&'static str`, at most 6 of them. In the text,
//! `{:x}`, `{:#x}` and `{:.2}` are allowed too. Keys and user data do not belong in a log.

/// How important a message is. From the most to the least: `Error`, `Warn`, `Info`, `Debug`.
pub use auris_log::Level;
/// What can be a value of a message.
pub use auris_log::Loggable;
#[doc(hidden)]
pub use auris_log::{Decimal as __Decimal, Value as __Value, Whole as __Whole};
/// Logs details for whoever looks for a mistake. They are sent only after `set_level(Level::Debug)`.
pub use auris_macros::log_debug as debug;
/// Logs that something does not work.
pub use auris_macros::log_error as error;
/// Logs what the program does.
pub use auris_macros::log_info as info;
/// Logs that something may stop working.
pub use auris_macros::log_warn as warn;

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use auris_start_esp32::log::{__write, STACK, over_cable, set_level};

/// Without a chip there is no cable. A test of a program compiles all the same.
#[cfg(not(all(feature = "esp32", target_arch = "xtensa")))]
#[doc(hidden)]
pub fn __write(_: Level, _: u16, _: &[__Value]) {}

/// The text goes into a part of the program file that no device gets. Its place there is its number.
#[doc(hidden)]
#[macro_export]
macro_rules! __log {
    ($level:ident $name:literal $text:literal $(, $value:expr)*) => {{
        const TEXT: &::core::primitive::str = ::core::concat!(
            $name, "\t", ::core::file!(), "\t", ::core::line!(), "\t", $text, "\n"
        );
        #[cfg_attr(target_os = "none", unsafe(link_section = ".auris_log"))]
        static ENTRY: [::core::primitive::u8; TEXT.len()] = *TEXT.as_bytes().first_chunk().unwrap();
        $crate::log::__write(
            $crate::log::Level::$level,
            (&raw const ENTRY) as ::core::primitive::usize as ::core::primitive::u16,
            &[$($value),*],
        );
    }};
}
