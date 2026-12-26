//! Flash windows. While flash is written, the processor cannot fetch code from it. So threads and
//! most interrupt handlers stand still. A window makes that visible.

use crate::{
    port,
    thread::{ThreadCx, with},
    time::Duration,
};

/// What a listener hears about a flash operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashWindow {
    /// Threads and handlers that may use flash are about to stop.
    Opens,
    /// They were stopped for this long.
    Closed(Duration),
}

/// Runs one flash operation while nothing else uses flash, and tells the listener before and after.
/// Keep it to one sector or page, so that urgent work gets in between two of them.
///
/// `operation` must not call the kernel.
pub fn flash_window<R>(_cx: &ThreadCx, operation: impl FnOnce() -> R) -> R {
    let listener = with(|core| core.flash_listener);
    if let Some(listener) = listener {
        listener(FlashWindow::Opens);
    }
    // SAFETY: the two calls are a pair, and nothing in between can return early. A panic
    // does not come back.
    let (result, time) = unsafe {
        let masked = port::auris_port_enter_window();
        let start = port::auris_port_now();
        let result = operation();
        let time = port::auris_port_now() - start;
        port::auris_port_exit_window(masked);
        (result, time)
    };
    with(|core| core.longest_window = core.longest_window.max(time));
    if let Some(listener) = listener {
        listener(FlashWindow::Closed(Duration::from_micros(time)));
    }
    result
}

/// Sets the function that hears about every flash window, in the thread that opens it.
pub fn on_flash_window(_cx: &ThreadCx, listener: Option<fn(FlashWindow)>) {
    with(|core| core.flash_listener = listener);
}

/// How long the longest flash window so far has lasted.
pub fn longest_flash_window(_cx: &ThreadCx) -> Duration {
    Duration::from_micros(with(|core| core.longest_window))
}
