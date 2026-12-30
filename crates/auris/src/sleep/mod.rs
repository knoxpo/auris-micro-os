//! Deep sleep, with the feature `sleep`. `auris build` turns it on if `auris.toml` has `[services.sleep]`,
//! and `wake = true` in the board file names the buttons that wake the device.
//!
//! **Waking up is a new start.** The bootloader checks the program and starts it from its top. RAM is empty,
//! and only what is [`Kept`] is still there.
//!
//! ```ignore
//! use auris::{Duration, ThreadCx, println, sleep::{self, Kept, Wake}};
//!
//! auris::board!();
//!
//! #[auris::kept]
//! static COUNT: Kept<u32> = Kept::new();
//!
//! #[auris::main(priority = 5, stack = 4096)]
//! fn sensor(cx: ThreadCx) -> ! {
//!     let board = board::Board::take().expect("only this thread takes the board");
//!     let count = COUNT.get(&cx).unwrap_or(0) + 1;
//!     COUNT.set(&cx, &count);
//!     match sleep::woken() {
//!         Some(Wake::Buttons(which)) if which.has(&board.button) => println!("the button"),
//!         Some(_) => println!("wake-up {count}"),
//!         None => println!("a new start"),
//!     }
//!     loop {
//!         let Err(why) = sleep::now(&cx);
//!         println!("still awake: {why:?}");
//!         cx.sleep(Duration::from_millis(1000));
//!     }
//! }
//! ```
//!
//! The loop belongs there. The device does not sleep while a new version is on trial, for example, and the
//! thread has to go on until it does.

pub use auris_sleep::place::Keep;
use auris_sleep::place::Place;

/// A value that survives deep sleep and a restart, for a static with `#[auris::kept]`. It can be a number, a
/// `bool`, an array, or a struct of those with `#[derive(Kept)]`.
///
/// **It is not storage.** Without power it is gone, and after an update as well.
#[derive(Debug)]
pub struct Kept<T: Keep>(Place<T>);

impl<T: Keep> Kept<T> {
    #[expect(clippy::new_without_default, reason = "only a static can be kept")]
    pub const fn new() -> Self {
        Self(Place::new())
    }
}

pub use auris_macros::Kept;

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
mod device;
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use device::*;
