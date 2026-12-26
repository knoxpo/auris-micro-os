//! Auris Micro OS for programs. This is the only package that a program needs.
//!
//! A program declares its threads and passes them to [`app!`]:
//!
//! ```
//! #![no_std]
//! # extern crate std;
//! # fn main() {}
//! use auris::{Duration, Priority, Stack, Thread, ThreadCx};
//!
//! static STACK: Stack<4096> = Stack::new();
//! static HELLO: Thread = Thread::new("hello", Priority::new(5), &STACK, hello);
//!
//! auris::app!(HELLO);
//!
//! fn hello(cx: ThreadCx) -> ! {
//!     loop {
//!         cx.sleep(Duration::from_millis(1000));
//!     }
//! }
//! ```
//!
//! The chip is a feature of this package, such as `esp32`. Nothing here depends on how the
//! port to a chip is made, so a new port does not change any program.
#![no_std]

pub use auris_kernel::{
    Deadline, Duration, EventFlags, Full, Instant, IsrCx, MAX_THREADS, Mutex, MutexGuard, NoRoom,
    Priority, Queue, RecursiveMutex, SLICE, Semaphore, Stack, Thread, ThreadCx, ThreadId,
    ThreadInfo, TimedOut, Wait, info, spawn_raw,
};

#[cfg(all(target_os = "none", not(feature = "esp32")))]
compile_error!("choose the chip as a feature of the auris package, such as features = [\"esp32\"]");

/// The most threads that [`app!`] takes. The system keeps two for itself.
pub const MAX_APP_THREADS: usize = MAX_THREADS - 2;

/// Names the threads of the program. The system starts all of them once the chip is ready.
/// Use it once, outside any function.
///
/// Too many threads do not compile:
///
/// ```compile_fail,E0080
/// # fn main() {}
/// use auris::{Priority, Stack, Thread};
/// static STACK: Stack<1024> = Stack::new();
/// static T: Thread = Thread::new("t", Priority::new(1), &STACK, |_| loop {});
/// auris::app!(
///     T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T, T
/// );
/// ```
#[macro_export]
macro_rules! app {
    ($($thread:path),+ $(,)?) => {
        const _: () = {
            const THREADS: &[&$crate::Thread] = &[$(&$thread),+];
            assert!(
                THREADS.len() <= $crate::MAX_APP_THREADS,
                "app! has more threads than auris::MAX_APP_THREADS"
            );
            // The port to the chip looks for this name.
            #[allow(unsafe_code, reason = "no other package uses this name")]
            #[unsafe(no_mangle)]
            static AURIS_APP_THREADS: &[&$crate::Thread] = THREADS;
        };
    };
}

/// Prints one line on the serial port, at 115200 baud. Returns when all of it is in the
/// send buffer, which holds 126 bytes. Lines can mix if several threads print at once.
#[cfg(feature = "esp32")]
#[macro_export]
macro_rules! println {
    ($($part:tt)*) => {
        $crate::__print(::core::format_args!("{}\n", ::core::format_args!($($part)*)))
    };
}

#[cfg(feature = "esp32")]
#[doc(hidden)]
pub use auris_start_esp32::print as __print;
