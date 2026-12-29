//! Threads, the two kinds of context, and the lock around the scheduler.

use core::{cell::UnsafeCell, marker::PhantomData};

use crate::{
    port,
    sched::{Core, Priority, State, ThreadId},
    time::{Deadline, Duration, Instant, TimedOut},
};

struct Global(UnsafeCell<Core>);
// SAFETY: only `with` reaches the content, and it masks every interrupt that could too.
unsafe impl Sync for Global {}
static KERNEL: Global = Global(UnsafeCell::new(Core::new()));

/// Runs `f` in a critical section. `f` must be short and must not call `with` again.
///
/// Never inlined, so that a port can place all critical sections in fast memory.
#[inline(never)]
pub(crate) fn with<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    // SAFETY: with interrupts masked on the only core, nothing else can hold this
    // reference, and no `f` in this crate calls `with`.
    unsafe {
        let state = port::auris_port_enter();
        let result = f(&mut *KERNEL.0.get());
        port::auris_port_exit(state);
        result
    }
}

/// Like `with`, then switches if `f` made a more urgent thread ready. For threads only.
///
/// If the caller has masked interrupts, a switch waits until it allows them again. A call
/// that has to block cannot wait for that, so it panics.
pub(crate) fn act<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    let (result, due, may_go_on) = with(|core| {
        let result = f(core);
        let due = core.switch_due();
        if !due {
            port::set_alarm(core);
        }
        (result, due, core.may_go_on())
    });
    if due {
        // SAFETY: outside the critical section.
        let switched = unsafe { port::auris_port_reschedule() };
        assert!(
            switched || may_go_on,
            "a thread cannot block while interrupts are masked"
        );
    }
    result
}

/// Proof of running in a thread. Every call that may block asks for one, and an interrupt
/// handler has none, so a blocking call in an interrupt does not compile.
///
/// ```compile_fail,E0308
/// use auris_kernel::*;
/// static READY: Semaphore = Semaphore::new(0);
/// fn handler(cx: &IsrCx) {
///     READY.acquire(cx, Deadline::NEVER);
/// }
/// ```
///
/// The same handler with a call made for interrupts does compile:
///
/// ```no_run
/// use auris_kernel::*;
/// static READY: Semaphore = Semaphore::new(0);
/// fn handler(cx: &IsrCx) {
///     READY.release_from_isr(cx);
/// }
/// ```
pub struct ThreadCx(PhantomData<*mut ()>);

/// Proof of running in an interrupt handler.
pub struct IsrCx(PhantomData<*mut ()>);

impl IsrCx {
    /// Ends the turn of the thread that was interrupted.
    pub fn give_way(&self) {
        with(Core::give_way);
    }

    /// # Safety
    /// Only for a port, in an interrupt that ends by asking [`port::switch_due`].
    pub unsafe fn new() -> Self {
        Self(PhantomData)
    }
}

impl ThreadCx {
    /// # Safety
    /// Only in the entry function of a thread made with [`spawn_raw`].
    pub unsafe fn new() -> Self {
        Self(PhantomData)
    }

    /// Ends this thread and frees its place. Its stack is in use until the switch away
    /// from it, so only another thread may reuse that memory. Its variables are not dropped: do
    /// that first for whatever has to be switched off or given back. Panics if it holds a mutex,
    /// because nobody could ever unlock it.
    pub fn exit(self) -> ! {
        let held = with(|core| {
            let me = core.current().expect("a thread is running");
            core.slots[me.index as usize].held
        });
        assert!(held == 0, "a thread that holds a mutex cannot end");
        act(|core| {
            let me = core.current().expect("a thread is running");
            core.remove(me.index);
        });
        unreachable!("a thread that ended does not run")
    }

    pub fn now(&self) -> Instant {
        Instant::from_micros(port::now())
    }

    pub fn sleep_until(&self, until: Instant) {
        block_if(|core| {
            if until.as_micros() > port::now() {
                core.block(0, until.as_micros(), None);
            }
        });
    }

    pub fn sleep(&self, time: Duration) {
        self.sleep_until(self.now() + time);
    }

    /// Lets others of the same priority go first.
    pub fn give_way(&self) {
        act(Core::give_way);
    }

    pub fn id(&self) -> ThreadId {
        with(|core| core.current()).expect("a thread is running")
    }

    /// Waits for [`ThreadId::notify`] and returns all bits set since the last time.
    pub fn wait_notification(&self, deadline: Deadline) -> Result<u32, TimedOut> {
        let on = notification_of(self.id());
        wait_for(on, deadline, |core| {
            let index = core.current().expect("a thread is running").index as usize;
            let bits = core::mem::take(&mut core.slots[index].notified);
            (bits != 0).then_some(bits)
        })
    }
}

/// A number no object can have as its address.
fn notification_of(id: ThreadId) -> usize {
    id.index as usize + 1
}

impl ThreadId {
    /// Sets bits in a thread's notification. Does nothing if the thread has ended.
    pub fn notify(self, _cx: &ThreadCx, bits: u32) {
        act(|core| self.notify_in(core, bits));
    }

    pub fn notify_from_isr(self, _cx: &IsrCx, bits: u32) {
        with(|core| self.notify_in(core, bits));
    }

    /// Like [`notify`](Self::notify), for code that does not know who calls it, such as the waker of
    /// an async task. Works in a thread, also with interrupts masked, and in a handler.
    pub fn notify_from_anywhere(self, bits: u32) {
        with(|core| self.notify_in(core, bits));
        // Not `act`: a handler can interrupt a thread that is about to block, and `act` would take
        // that for a mistake of this caller.
        if port::switch_due() {
            // SAFETY: outside the critical section. In a handler, interrupts are masked, so the
            // switch waits until it ends.
            unsafe { port::auris_port_reschedule() };
        }
    }

    fn notify_in(self, core: &mut Core, bits: u32) {
        if core.exists(self) {
            core.slots[self.index as usize].notified |= bits;
            core.wake_first(notification_of(self));
        }
    }

    /// The priority in force now, with inheritance.
    pub fn priority(self) -> Option<Priority> {
        with(|core| core.exists(self).then(|| core.level(self)))
    }

    /// Whether the thread waits for something, instead of running or being ready to.
    pub fn is_blocked(self) -> bool {
        with(|core| {
            let slot = &core.slots[self.index as usize];
            core.exists(self) && matches!(slot.state, State::Blocked { .. })
        })
    }

    pub fn set_priority(self, _cx: &ThreadCx, priority: Priority) {
        act(|core| {
            if core.exists(self) {
                core.set_priority(self, priority);
            }
        });
    }
}

/// Runs `f`, which may block the current thread, and switches away if it did.
fn block_if(f: impl FnOnce(&mut Core)) {
    act(f);
}

/// Tries until `attempt` succeeds, and sleeps on `on` in between.
pub(crate) fn wait_for<R>(
    on: usize,
    deadline: Deadline,
    mut attempt: impl FnMut(&mut Core) -> Option<R>,
) -> Result<R, TimedOut> {
    loop {
        let result = act(|core| {
            if let Some(result) = attempt(core) {
                return Some(Ok(result));
            }
            if deadline.passed() {
                return Some(Err(TimedOut));
            }
            core.block(on, deadline.0, None);
            None
        });
        if let Some(result) = result {
            return result;
        }
    }
}

const FILL: u8 = 0xA5;
/// Bytes at the bottom of a stack that must never change.
const GUARD: usize = 32;

/// Memory for one thread's stack.
#[repr(C, align(16))]
pub struct Stack<const N: usize>(UnsafeCell<[u8; N]>);
// SAFETY: only the thread that owns the stack uses it, and `Thread` lends it out once.
unsafe impl<const N: usize> Sync for Stack<N> {}

impl<const N: usize> Stack<N> {
    #[allow(clippy::new_without_default, reason = "a stack belongs in a static")]
    pub const fn new() -> Self {
        assert!(
            N >= 1024 && N.is_multiple_of(16),
            "a stack is a multiple of 16, at least 1024"
        );
        Self(UnsafeCell::new([0; N]))
    }
}

/// A thread declared at build time.
pub struct Thread {
    name: &'static str,
    entry: fn(ThreadCx) -> !,
    priority: Priority,
    stack: *mut u8,
    stack_size: usize,
}
// SAFETY: the pointer is only used by `start`, which panics if it runs twice.
unsafe impl Sync for Thread {}

impl Thread {
    /// `stack` must not be shared with another thread. `start` checks that.
    pub const fn new<const N: usize>(
        name: &'static str,
        priority: Priority,
        stack: &'static Stack<N>,
        entry: fn(ThreadCx) -> !,
    ) -> Self {
        Self {
            name,
            entry,
            priority,
            stack: stack.0.get().cast(),
            stack_size: N,
        }
    }
}

extern "C" fn run(thread: usize) -> ! {
    // SAFETY: `start` passed the address of a `&'static Thread`.
    let thread = unsafe { &*(thread as *const Thread) };
    (thread.entry)(ThreadCx(PhantomData))
}

fn idle(_: ThreadCx) -> ! {
    loop {
        // SAFETY: called from a thread, outside a critical section.
        unsafe { port::auris_port_idle() };
    }
}
static IDLE_STACK: Stack<2048> = Stack::new();
static IDLE: Thread = Thread::new("idle", Priority::IDLE, &IDLE_STACK, idle);

/// All thread slots are in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRoom;

/// Starts the kernel with these threads. The boot code calls it once, with interrupts
/// masked. Panics if two threads share a stack, there are too many, or it already ran.
pub fn start(threads: &'static [&'static Thread]) -> ! {
    let again = with(|core| core::mem::replace(&mut core.started, true));
    assert!(!again, "the kernel has already started");
    for (i, a) in threads.iter().enumerate() {
        assert!(
            threads[..i].iter().all(|b| a.stack != b.stack),
            "two threads share a stack"
        );
    }
    for &thread in [&IDLE].iter().chain(threads) {
        // SAFETY: each stack is a static that is lent out here, once.
        let added = unsafe {
            spawn_raw(
                thread.name,
                thread.priority,
                thread.stack,
                thread.stack_size,
                run,
                core::ptr::from_ref(thread) as usize,
            )
        };
        added.expect("more threads than MAX_THREADS");
    }
    // SAFETY: the idle thread exists, so there is something to run.
    unsafe { port::auris_port_start() }
}

/// Adds a thread from raw parts. It runs at once if it is more urgent than the caller,
/// which must be a thread or the boot code before [`start`].
///
/// # Safety
/// `stack` must be `size` bytes, aligned to 16, and belong to this thread until it ends.
/// `entry` must be sound to call with `arg`.
pub unsafe fn spawn_raw(
    name: &'static str,
    priority: Priority,
    stack: *mut u8,
    size: usize,
    entry: extern "C" fn(usize) -> !,
    arg: usize,
) -> Result<ThreadId, NoRoom> {
    // SAFETY: promised by the caller.
    let stack_pointer = unsafe {
        stack.write_bytes(FILL, size);
        port::auris_port_first_frame(stack.add(size), entry, arg)
    };
    // Copied out here, because reading flash can take longer than a critical section may.
    let mut short = [0; port::NAME_LEN];
    for (to, from) in short.iter_mut().zip(name.bytes()) {
        *to = from;
    }
    let (id, running) = with(|core| {
        let id = core.add(name, priority).ok_or(NoRoom)?;
        // SAFETY: in a critical section, and the thread has not run yet.
        unsafe { port::auris_port_name(id.index as usize, short) };
        let slot = &mut core.slots[id.index as usize];
        slot.stack_pointer = stack_pointer;
        slot.stack_bottom = stack as usize;
        slot.stack_size = size;
        Ok((id, core.current().is_some()))
    })?;
    if running {
        act(|_| ());
    }
    Ok(id)
}

/// The number of the running thread, as for [`info`], if the kernel has started.
pub fn current_index() -> Option<usize> {
    with(|core| core.current().map(|id| id.index as usize))
}

/// What a debugger or a report wants to know about a thread.
#[derive(Clone, Copy, Debug)]
pub struct ThreadInfo {
    pub name: &'static str,
    pub priority: Priority,
    pub blocked: bool,
    pub stack_size: usize,
    /// The most stack this thread has ever used.
    pub stack_used: usize,
}

/// Describes the thread in slot `index`, or `None` if the slot is free.
pub fn info(index: usize) -> Option<ThreadInfo> {
    let (slot, priority) = with(|core| {
        let slot = *core.slots.get(index)?;
        let id = core.id(index as u8);
        core.exists(id).then(|| (slot, core.level(id)))
    })?;
    let bottom = slot.stack_bottom as *const u8;
    let untouched = (0..slot.stack_size)
        // SAFETY: inside the stack. Racing with its thread can only give a stale count.
        .take_while(|&i| unsafe { bottom.add(i).read_volatile() } == FILL)
        .count();
    Some(ThreadInfo {
        name: slot.name,
        priority,
        blocked: matches!(slot.state, State::Blocked { .. }),
        stack_size: slot.stack_size,
        stack_used: slot.stack_size - untouched,
    })
}

/// Returns the name of the running thread if it has overrun its stack. The port asks at
/// every switch.
pub fn stack_check() -> Option<&'static str> {
    with(|core| {
        let id = core.current()?;
        let slot = &core.slots[id.index as usize];
        let guard = slot.stack_bottom as *const u32;
        let intact = u32::from_ne_bytes([FILL; 4]);
        // Word by word, because comparing arrays calls `memcmp`, which took 2 us in the ESP32's ROM.
        let changed = (0..GUARD / 4).fold(0, |changed, i| {
            // SAFETY: the bottom of a stack that is at least 1024 bytes and aligned to 16. Nothing
            // writes there meanwhile, because interrupts are masked.
            changed | unsafe { guard.add(i).read() } ^ intact
        });
        (changed != 0).then_some(slot.name)
    })
}

// Down here, because the messages of a panic hold line numbers.
/// The thread with this number, as for [`info`], if it is one of `threads`. So it is not one of the
/// kernel, nor one that [`spawn_raw`] made.
pub fn find(threads: &[&Thread], index: usize) -> Option<ThreadId> {
    let (id, bottom) = with(|core| {
        let slot = core.slots.get(index)?;
        (slot.state != State::Free).then(|| (core.id(index as u8), slot.stack_bottom))
    })?;
    // Each of them has a stack of its own, which no other thread ever gets.
    let is_one = threads.iter().any(|t| t.stack as usize == bottom);
    is_one.then_some(id)
}

/// Whether every other thread waits for something. The idle thread does not count. For a thread that wants to
/// send the chip to sleep, with interrupts masked until it does.
pub fn is_alone() -> bool {
    with(|core| core.is_alone())
}
