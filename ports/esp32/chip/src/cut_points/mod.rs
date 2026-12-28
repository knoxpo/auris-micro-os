//! Stops the chip at one of the 11 points of an update where the power may go, for tests.
//!
//! With the feature, [`hooked`] stands in for the modules that use flash, the serial line and the watchdog, and
//! asks here before and after each operation. Without it, those modules are as they are.
//!
//! **No normal program and no normal bootloader holds this.** Only a build with the feature `cut-points`
//! of this package has it, and `scripts/update_test.sh` alone asks for that, for `points` and `pull`.
//!
//! The computer asks for a stop with a line of text, `cut`, the point, the way, how many operations of
//! this point pass before, and a percentage, such as `cut 05 d 000 040`. It counts once. The ways are:
//!
//! - `b`: the chip stands still right before the operation.
//! - `a`: it stands still right after it.
//! - `d`: a watchdog resets the chip while the operation runs, after this part of its usual time. If the
//!   operation was over before, the chip says so and stands still.
//! - `r`: it does the operation over and over, until the power goes or somebody resets it, or for a minute.
//!   Before each erase, the first bytes come back. A write is split into [`steps`] of one bit. If nothing
//!   else is in the sector, it is erased and written again every 0.2 s, and says how much of that the erase
//!   takes. If something is, the write happens once, and lasts for the percentage of a minute.
//!
//! What this can hide: with `b` and `a`, nothing is written when the power goes. With `d`, the flash chip
//! keeps its power and ends an erase by itself. With `r`, most of the small writes store what is there
//! already, and only some change a bit. An end at a write can also meet the erase that this adds before it.

mod finder;
#[cfg(target_arch = "xtensa")]
pub(crate) mod hooked;
mod steps;
#[cfg(target_arch = "xtensa")]
mod stop;

pub use finder::{Finder, Operation};
pub use steps::{step, steps};
