//! Auris Micro OS for programs. This is the only package that a program needs.
//!
//! A thread is a function with a decorator. The one under [`main`] is the first, and lists the others:
//!
//! ```
//! # #![no_std]
//! # extern crate std;
//! # fn main() {}
//! use auris::{Duration, ThreadCx};
//!
//! #[auris::main(priority = 5, stack = 4096)]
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

/// Runs async tasks in this thread for good. The function that it takes spawns the first ones. Several
/// threads can each run tasks of their own. Needs the feature `async`.
///
/// ```
/// # fn main() {}
/// use auris::{ThreadCx, embassy_time::Timer};
///
/// #[auris::main(priority = 10, stack = 16384)]
/// fn lamp(cx: ThreadCx) -> ! {
///     // Calls that block go here.
///     auris::run_tasks(&cx, |spawner| spawner.spawn(blink().unwrap()))
/// }
///
/// #[auris::task]
/// async fn blink() {
///     loop {
///         Timer::after_millis(500).await;
///     }
/// }
/// ```
#[cfg(feature = "async")]
pub use auris_async::run as run_tasks;
/// Makes the module `board` from `auris.toml` and the board file that it names. Use it once,
/// at the top of the program.
///
/// `board::Board` has one field for each bus and device in the board file, with the types in
/// `auris::wiring`. So the program names a device, never a pin, and a device that the board
/// does not have does not compile. A wrong board file does not compile either, and the message
/// says the file, the line and the reason.
///
/// ```ignore
/// use auris::embedded_hal::digital::OutputPin;
///
/// auris::board!();
///
/// fn blink(cx: ThreadCx) -> ! {
///     let mut board = board::Board::take().expect("only this thread takes the board");
///     let _ = board.status_led.output.set_high();
/// #   loop {}
/// }
/// ```
pub use auris_macros::board;
/// Makes a function the first thread of the program. Use it once.
///
/// It takes the settings of [`thread`], and two for the whole program:
///
/// - `threads`, the other threads, by the names of their functions. The system starts all of them
///   once the chip is ready. A thread that is not in this list does not run, and the compiler
///   warns about it. A [`Thread`] that is made by hand has no such function, and needs [`app!`].
/// - `supervisor`, a [`Supervisor`]. It resets the device if a thread does not check in before its
///   limit, and lets a new version stay after an update only if it passes its self-test within 60
///   seconds. Without one, nothing watches the program after the first 5 seconds.
///
/// ```
/// # fn main() {}
/// use auris::{CheckIn, Duration, Supervisor, ThreadCx};
///
/// static ALIVE: CheckIn = CheckIn::new("sensor", Duration::from_millis(500));
/// static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]);
///
/// #[auris::main(priority = 7, stack = 4096, threads = [sensor], supervisor = SUPERVISOR)]
/// fn panel(cx: ThreadCx) -> ! {
///     loop {
///         cx.sleep(Duration::from_millis(5));
///     }
/// }
///
/// #[auris::thread(priority = 5, stack = 2048)]
/// fn sensor(cx: ThreadCx) -> ! {
///     loop {
///         ALIVE.check_in(&cx);
///         cx.sleep(Duration::from_millis(100));
///     }
/// }
/// ```
///
/// With the feature `async`, main can be an `async fn` that takes a `Spawner`. `auris::task` shows one.
///
/// The decorators use [`app!`], so a program has either this or `app!`.
pub use auris_macros::main;
/// Makes an `async fn` a task, which an async [`main`] or [`run_tasks`] spawns. Needs the feature `async`.
///
/// ```
/// # #![no_std]
/// # extern crate std;
/// # fn main() {}
/// use auris::{Spawner, embassy_time::Timer};
///
/// #[auris::main(priority = 10, stack = 16384)]
/// async fn lamp(spawner: Spawner) {
///     spawner.spawn(blink().unwrap());
/// }
///
/// #[auris::task]
/// async fn blink() {
///     loop {
///         Timer::after_millis(500).await;
///     }
/// }
/// ```
///
/// Tasks run inside a thread, and share its stack. While none of them has anything to do, the thread
/// sleeps. An async main is the first task of its thread. It may return, and the others go on.
///
/// **A task must not block**, or all tasks of its thread wait too. So it gets no [`ThreadCx`]. A program
/// that needs one first has a plain main that ends with [`run_tasks`].
///
/// This is the decorator of Embassy's executor, and takes the same settings. With
/// `#[auris::task(pool_size = 2)]`, two of the task can run at once.
#[cfg(feature = "async")]
pub use auris_macros::task;
/// Makes a function a thread, with the name of the function. It runs if [`main`] lists it.
///
/// Both settings have to be there:
///
/// - `priority`, from 1 to 31. The most urgent thread has the highest.
/// - `stack`, in bytes, a multiple of 16 and at least 1024.
///
/// Each takes a number or a constant. The function takes a [`ThreadCx`] and never returns, but can
/// end with `cx.exit()`. [`app!`] takes the thread too, as `sensor::THREAD` for a function `sensor`.
pub use auris_macros::thread;
#[cfg(feature = "async")]
#[doc(hidden)]
pub use embassy_executor as __embassy_executor;
/// Starts async tasks. An async [`main`] gets one. Needs the feature `async`.
#[cfg(feature = "async")]
pub use embassy_executor::Spawner;
/// The traits of the pins, so that a program needs no other package for them.
pub use embedded_hal;
/// Timers, channels and joins for async tasks, from the Embassy project, in the versions that were tested
/// together. Need the feature `async`.
#[cfg(feature = "async")]
pub use {embassy_futures, embassy_sync, embassy_time};

// The start package has code only for the chip.
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub mod power;
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub mod wiring;

/// Answers commands on the running device over the cable, with the feature `shell`. A program without it
/// holds none of this code.
///
/// **It is open to whoever has the cable,** so it is only for development. `auris ota sign` refuses a
/// program that uses it.
///
/// It needs a thread of its own:
///
/// ```ignore
/// use auris::shell::{self, Access};
///
/// const ACCESS: Access = Access {
///     product: env!("CARGO_PKG_NAME"),
/// };
///
/// #[auris::thread(priority = 2, stack = shell::STACK)]
/// fn console(cx: ThreadCx) -> ! {
///     shell::over_cable(cx, &ACCESS)
/// }
/// ```
///
/// Together with updates, both use one thread, with `update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS)`
/// and the stack of updates.
#[cfg(all(feature = "shell", feature = "esp32", target_arch = "xtensa"))]
pub use auris_start_esp32::shell;

/// Takes signed updates, with the feature `update`. A program without it holds none of this code.
///
/// It needs a thread of its own:
///
/// ```ignore
/// use auris::update::{self, Epoch, Product};
///
/// const PRODUCT: Product = Product {
///     name: env!("CARGO_PKG_NAME"),
///     board_revision: 1,
///     epoch: Epoch::new(0),
///     keys: &[(1, *include_bytes!("../lamp.pub"))],
/// };
///
/// #[auris::thread(priority = 3, stack = update::STACK)]
/// fn updates(cx: ThreadCx) -> ! {
///     update::over_cable(cx, &PRODUCT, || Ok(()))
/// }
/// ```
#[cfg(all(feature = "update", feature = "esp32", target_arch = "xtensa"))]
pub use auris_start_esp32::update;

#[cfg(all(target_os = "none", not(feature = "esp32")))]
compile_error!("choose the chip as a feature of the auris package, such as features = [\"esp32\"]");

/// What the last crashes left behind.
pub use auris_crash::{Kind as CrashKind, Record as CrashRecord, StackUse};
pub use auris_supervisor::{Check, CheckIn, Supervisor};

/// Reads a crash record from flash. 0 is the latest one, 1 the one before it, and so on. `None` if
/// there are not so many. The device keeps the last 16 in Micro, 4 in Lite and 2 in Nano.
///
/// ```ignore
/// for record in (0..).map_while(|n| auris::crash_record(&cx, n)) {
///     println!("{:?} in {:?}: {:?}", record.kind, record.thread, record.message);
/// }
/// ```
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use auris_start_esp32::crash_record;

/// The most threads that [`app!`] takes. The system keeps two for itself.
pub const MAX_APP_THREADS: usize = MAX_THREADS - 2;

/// Names the threads of the program, for one that does not use [`main`]. The system starts all of them
/// once the chip is ready. Use it once, outside any function.
///
/// With a [`Supervisor`], the hardware watchdog stays on for as long as the program runs. A thread
/// that does not check in before its limit resets the device, and leaves a record with its name.
/// So does a new version that does not pass its self-test within 60 seconds after an update, and
/// then the device goes back to the version before. Without a supervisor, a new version counts as
/// working after 5 seconds, and nothing watches the program after that.
///
/// ```
/// # fn main() {}
/// use auris::{CheckIn, Duration, Priority, Stack, Supervisor, Thread, ThreadCx};
///
/// static STACK: Stack<4096> = Stack::new();
/// static SENSOR: Thread = Thread::new("sensor", Priority::new(5), &STACK, sensor);
/// static ALIVE: CheckIn = CheckIn::new("sensor", Duration::from_millis(500));
/// static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]).self_test(&[("sensor", works)]);
///
/// auris::app!(SENSOR; supervisor = SUPERVISOR);
///
/// fn sensor(cx: ThreadCx) -> ! {
///     loop {
///         ALIVE.check_in(&cx);
///         cx.sleep(Duration::from_millis(100));
///     }
/// }
///
/// /// Runs only while a new version is on trial, and has to answer at once.
/// fn works() -> bool {
///     true
/// }
/// ```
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
        $crate::__app!(::core::option::Option::None; $($thread),+);
    };
    ($($thread:path),+ $(,)?; supervisor = $supervisor:path $(,)?) => {
        $crate::__app!(::core::option::Option::Some(&$supervisor); $($thread),+);
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __app {
    ($supervisor:expr; $($thread:expr),+) => {
        const _: () = {
            const THREADS: &[&$crate::Thread] = &[$(&$thread),+];
            ::core::assert!(
                THREADS.len() <= $crate::MAX_APP_THREADS,
                "the program has more threads than auris::MAX_APP_THREADS"
            );
            // The port to the chip looks for these names.
            #[unsafe(no_mangle)]
            static AURIS_APP_THREADS: &[&$crate::Thread] = THREADS;
            #[unsafe(no_mangle)]
            static AURIS_APP_SUPERVISOR: ::core::option::Option<&$crate::Supervisor> = $supervisor;
        };
    };
}

/// For the code of `board!`, which cannot see the features of this package.
#[cfg(feature = "async")]
#[doc(hidden)]
#[macro_export]
macro_rules! __if_async {
    ($($code:tt)*) => { $($code)* };
}

/// For the code of `board!`, which cannot see the features of this package.
#[cfg(not(feature = "async"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __if_async {
    ($($code:tt)*) => {};
}

/// Prints one line on the serial port, at 115200 baud. Returns when all of it is in the
/// send buffer, which holds 126 bytes. Lines can mix if several threads print at once.
#[cfg(feature = "esp32")]
#[macro_export]
macro_rules! println {
    () => {
        $crate::println!("")
    };
    ($($part:tt)*) => {
        $crate::__print(::core::format_args!("{}\n", ::core::format_args!($($part)*)))
    };
}

#[cfg(feature = "esp32")]
#[doc(hidden)]
pub use auris_start_esp32::print as __print;

/// The traits of serial lines, so that a program needs no other package for them.
pub use embedded_io;

// Down here, because the messages of a panic hold line numbers. So a program without this feature stays the
// same to the byte.
#[cfg(feature = "log")]
pub mod log;

/// One interface for each kind of device, such as a light, whatever part is behind it. A program that uses
/// it stays the same with another part.
///
/// ```
/// # fn main() {}
/// use auris::device::{Error, light::v1::Light, wait};
///
/// /// Works with every light: on a pin, or on a PWM output.
/// fn blink(lamp: &mut impl Light, times: u32) -> Result<(), Error> {
///     for _ in 0..times {
///         wait(lamp.turn(true))?;
///         wait(lamp.turn(false))?;
///     }
///     Ok(())
/// }
/// ```
pub use auris_device as device;
