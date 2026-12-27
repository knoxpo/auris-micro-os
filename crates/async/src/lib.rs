//! Async tasks on Auris: the executor of the Embassy project inside a kernel thread.
//!
//! [`run`] turns the calling thread into an executor. While no task has anything to do, the thread
//! sleeps in the kernel until a waker or a timer needs it. More urgent threads interrupt it like
//! any other thread, and tasks of one executor never interrupt each other. Several threads can each
//! run an executor of their own.
//!
//! `embassy-time` gets its time from the kernel's clock, and `critical-section` masks the same
//! interrupts as the kernel does. So packages that build on those two work, without knowing Auris.
//!
//! A task must not call the kernel's blocking functions, because all tasks of its thread would
//! wait too. Nothing checks that yet.
#![no_std]

use core::{cell::RefCell, task::Waker};

use auris_kernel::{Deadline, Instant, ThreadCx, ThreadId, port};
use critical_section::Mutex;
use embassy_executor::{Spawner, raw};
use embassy_time_driver::Driver;
use embassy_time_queue_utils::Queue;

/// Runs async tasks in this thread for good. `init` spawns the first ones.
pub fn run(cx: &ThreadCx, init: impl FnOnce(Spawner)) -> ! {
    let thread = cx.id();
    let executor = raw::Executor::new((&raw const thread).cast_mut().cast());
    // SAFETY: this function never returns and a panic does not unwind on a chip, so `executor` and
    // `thread` stay where they are for good.
    let executor: &'static raw::Executor =
        unsafe { core::mem::transmute::<&raw::Executor, &'static raw::Executor>(&executor) };
    init(executor.spawner());
    loop {
        // SAFETY: only this loop calls it, and never from inside itself.
        unsafe { executor.poll() };
        // This also wakes the tasks whose time has come. Then the wait below ends at once.
        let next = TIMERS.with(|timers| timers.next_expiration(port::now()));
        let next = match next {
            u64::MAX => Deadline::NEVER,
            at => Deadline::at(Instant::from_micros(at)),
        };
        // Either end of the wait is a reason to look again.
        let _ = cx.wait_notification(next);
    }
}

/// The executor calls this when a task has something to do, from wherever its waker was used.
#[unsafe(export_name = "__pender")]
fn wake_thread(thread: *mut ()) {
    // SAFETY: `run` made every executor, with the address of a `ThreadId` that stays.
    let thread = unsafe { *thread.cast::<ThreadId>() };
    thread.notify_from_anywhere(1);
}

/// The timers of all executors. Each executor sleeps no longer than until the first of them, so it
/// is awake in time for its own.
struct Timers(Mutex<RefCell<Queue>>);

impl Timers {
    fn with<R>(&self, work: impl FnOnce(&mut Queue) -> R) -> R {
        critical_section::with(|cs| work(&mut self.0.borrow_ref_mut(cs)))
    }
}

impl Driver for Timers {
    fn now(&self) -> u64 {
        port::now()
    }

    /// Tasks call this while `run` polls them, and it asks for the next time afterwards.
    fn schedule_wake(&self, at: u64, waker: &Waker) {
        self.with(|timers| timers.schedule_wake(at, waker));
    }
}

embassy_time_driver::time_driver_impl!(
    static TIMERS: Timers = Timers(Mutex::new(RefCell::new(Queue::new())))
);
// Our clock counts microseconds.
const _: () = assert!(embassy_time_driver::TICK_HZ == 1_000_000);

#[cfg(target_os = "none")]
mod masked {
    use auris_kernel::port::{auris_port_enter, auris_port_exit};

    struct Kernel;
    critical_section::set_impl!(Kernel);

    // SAFETY: on the only core, nothing that may use such a section can run while those
    // interrupts are masked. The port gives back the state it found, so sections can be nested,
    // also with those of the kernel.
    unsafe impl critical_section::Impl for Kernel {
        unsafe fn acquire() -> usize {
            // SAFETY: `release` ends it.
            unsafe { auris_port_enter() }
        }
        unsafe fn release(state: usize) {
            // SAFETY: the caller hands back what `acquire` returned.
            unsafe { auris_port_exit(state) }
        }
    }
}
