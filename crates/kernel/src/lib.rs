//! The Auris Micro OS kernel: preemptive threads with fixed priorities.
//!
//! The kernel is the same on every processor. It reaches the chip only through [`port`],
//! never allocates, and has no periodic tick.
#![no_std]

pub mod port;
mod sched;
mod sync;
mod thread;
mod time;
#[cfg(feature = "times")]
mod times;
#[cfg(feature = "trace")]
pub mod trace;
mod window;

pub use sched::{MAX_THREADS, Priority, SLICE, ThreadId};
pub use sync::{EventFlags, Full, Mutex, MutexGuard, Queue, RecursiveMutex, Semaphore, Wait};
pub use thread::{
    IsrCx, NoRoom, Stack, Thread, ThreadCx, ThreadInfo, current_index, find, info, is_alone,
    spawn_raw, stack_check, start,
};
pub use time::{Deadline, Duration, Instant, TimedOut};
#[cfg(feature = "times")]
pub use times::{processor_time, slept};
pub use window::{FlashWindow, flash_window, longest_flash_window, on_flash_window};

pub const NAME: &str = "Auris Micro OS";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
