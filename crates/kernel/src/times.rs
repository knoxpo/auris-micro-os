//! How much processor time each thread has had. Only with the feature `times`.
//!
//! It is kept here and not with the threads, and the scheduler knows nothing of it. Each switch charges the time
//! since the one before to the thread that leaves. Time in interrupt handlers counts to the thread that they stop.

use core::cell::UnsafeCell;

use crate::{
    port,
    sched::{MAX_THREADS, ThreadId},
    thread::with,
};

struct Times {
    /// Per slot: the thread that the time belongs to, and its time in microseconds.
    threads: [(Option<ThreadId>, u64); MAX_THREADS],
    /// When the running thread was switched in.
    since: u64,
}

struct Global(UnsafeCell<Times>);
// SAFETY: only reached inside `with`, which masks every interrupt that could reach it too.
unsafe impl Sync for Global {}
static TIMES: Global = Global(UnsafeCell::new(Times {
    threads: [(None, 0); MAX_THREADS],
    since: 0,
}));

/// Called at each switch, inside `with`, while `leaving` is still the current thread.
pub(crate) fn switched(leaving: Option<ThreadId>) {
    // SAFETY: in a critical section, and nothing else holds a reference.
    let times = unsafe { &mut *TIMES.0.get() };
    let now = port::now();
    if let Some(id) = leaving {
        let slot = &mut times.threads[id.index as usize];
        // Another thread had this slot before, and has ended.
        if slot.0 != Some(id) {
            *slot = (Some(id), 0);
        }
        slot.1 += now - times.since;
    }
    times.since = now;
}

/// The chip slept for `us` microseconds on behalf of the running thread, and the clock was moved on by as much.
/// That time counts to no thread.
///
/// Call it before the next switch, with interrupts masked since the clock was moved.
pub fn slept(us: u64) {
    with(|_| {
        // SAFETY: in a critical section, and nothing else holds a reference.
        unsafe { (*TIMES.0.get()).since += us }
    });
}

/// The processor time of the thread in slot `index` so far, in microseconds. 0 for a free slot.
pub fn processor_time(index: usize) -> u64 {
    with(|core| {
        if index >= MAX_THREADS || !core.exists(core.id(index as u8)) {
            return 0;
        }
        let id = core.id(index as u8);
        // SAFETY: in a critical section, and nothing else holds a reference.
        let times = unsafe { &*TIMES.0.get() };
        let (of, past) = times.threads[index];
        let now = if core.current() == Some(id) {
            port::now() - times.since
        } else {
            0
        };
        if of == Some(id) { past + now } else { now }
    })
}
