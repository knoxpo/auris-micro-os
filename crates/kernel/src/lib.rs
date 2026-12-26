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

pub use sched::{MAX_THREADS, Priority, SLICE, ThreadId};
pub use sync::{EventFlags, Full, Mutex, MutexGuard, Queue, RecursiveMutex, Semaphore, Wait};
pub use thread::{
    IsrCx, NoRoom, Stack, Thread, ThreadCx, ThreadInfo, current_name, info, spawn_raw, stack_check,
    start,
};
pub use time::{Deadline, Duration, Instant, TimedOut};

pub const NAME: &str = "Auris Micro OS";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
