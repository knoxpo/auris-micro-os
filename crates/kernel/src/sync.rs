//! Ways for threads and interrupts to work together. All of them live in statics.

use core::{
    cell::UnsafeCell,
    marker::PhantomData,
    mem::MaybeUninit,
    ops::{Deref, DerefMut},
};

use crate::{
    sched::{Core, ThreadId},
    thread::{IsrCx, ThreadCx, act, wait_for, with},
    time::{Deadline, TimedOut},
};

/// State that is only touched while the kernel is locked.
struct Locked<T>(UnsafeCell<T>);
// SAFETY: `get` asks for the kernel's own state, which only exists inside the lock.
unsafe impl<T: Send> Sync for Locked<T> {}

impl<T> Locked<T> {
    const fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }

    fn get<'a>(&'a self, _locked: &'a mut Core) -> &'a mut T {
        // SAFETY: there is one `Core`, only reachable while the kernel is locked. Borrowing
        // it mutably means no second reference from here exists at the same time.
        unsafe { &mut *self.0.get() }
    }
}

fn address<T>(object: &T) -> usize {
    core::ptr::from_ref(object) as usize
}

/// A counting semaphore. Waiters get permits in order of priority, and nobody can take
/// one that was handed to a waiter.
pub struct Semaphore {
    count: Locked<u32>,
    max: u32,
}

impl Semaphore {
    pub const fn new(count: u32) -> Self {
        Self::with_max(count, u32::MAX)
    }

    /// Releases beyond `max` are dropped. A maximum of 1 makes a binary semaphore.
    pub const fn with_max(count: u32, max: u32) -> Self {
        assert!(count <= max);
        Self {
            count: Locked::new(count),
            max,
        }
    }

    pub fn acquire(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut> {
        let blocked = act(|core| {
            if self.take(core) {
                return Ok(false);
            }
            if deadline.passed() {
                return Err(TimedOut);
            }
            core.block(address(self), deadline.0, None);
            Ok(true)
        })?;
        if blocked && with(|core| core.timed_out()) {
            Err(TimedOut)
        } else {
            Ok(())
        }
    }

    pub fn try_acquire(&self) -> bool {
        with(|core| self.take(core))
    }

    /// Returns false if the semaphore was already full.
    pub fn release(&self, _cx: &ThreadCx) -> bool {
        act(|core| self.give(core))
    }

    pub fn release_from_isr(&self, _cx: &IsrCx) -> bool {
        with(|core| self.give(core))
    }

    fn take(&self, core: &mut Core) -> bool {
        let count = self.count.get(core);
        let free = *count > 0;
        if free {
            *count -= 1;
        }
        free
    }

    fn give(&self, core: &mut Core) -> bool {
        if core.wake_first(address(self)).is_some() {
            return true;
        }
        let count = self.count.get(core);
        let room = *count < self.max;
        if room {
            *count += 1;
        }
        room
    }
}

/// Who holds a mutex, and how many times.
struct Holder(Option<(ThreadId, u32)>);

struct RawMutex(Locked<Holder>);

impl RawMutex {
    const fn new() -> Self {
        Self(Locked::new(Holder(None)))
    }

    fn lock(&self, deadline: Deadline, again: bool) -> Result<(), TimedOut> {
        let blocked = act(|core| {
            let me = core.current().expect("a thread is running");
            let holder = self.0.get(core);
            let owner = match &mut holder.0 {
                None => {
                    holder.0 = Some((me, 1));
                    core.slots[me.index as usize].held += 1;
                    return Ok(false);
                }
                Some((owner, times)) if *owner == me => {
                    assert!(again, "this thread already holds the mutex");
                    *times += 1;
                    return Ok(false);
                }
                Some((owner, _)) => *owner,
            };
            if deadline.passed() {
                return Err(TimedOut);
            }
            core.block(address(self), deadline.0, Some(owner));
            Ok(true)
        })?;
        // `unlock` has already made this thread the holder, unless the wait timed out.
        if blocked && with(|core| core.timed_out()) {
            Err(TimedOut)
        } else {
            Ok(())
        }
    }

    fn unlock(&self) {
        let others = act(|core| {
            let me = core.current().expect("a thread is running");
            let holder = self.0.get(core);
            match &mut holder.0 {
                Some((owner, times)) if *owner == me => {
                    *times -= 1;
                    if *times > 0 {
                        return None;
                    }
                }
                _ => panic!("only the holder may unlock a mutex"),
            }
            core.slots[me.index as usize].held -= 1;
            let next = core.hand_over(address(self));
            self.0.get(core).0 = next.map(|(id, _)| (id, 1));
            if let Some((next, true)) = next {
                core.busy = true;
                Some((me, next))
            } else {
                core.settle(me);
                None
            }
        });
        // With more waiters the rest follows in sections of its own, so that interrupts do
        // not have to wait for all of it. No other thread runs before it is done.
        if let Some((me, next)) = others {
            with(|core| core.follow(address(self), next));
            act(|core| {
                core.busy = false;
                core.settle(me);
            });
        }
    }
}

/// Protects data that threads share. While a more urgent thread waits, the holder runs at
/// that thread's priority, so nothing in between can hold it up.
pub struct Mutex<T> {
    raw: RawMutex,
    value: UnsafeCell<T>,
}
// SAFETY: the raw mutex lets one thread at a time reach the value.
unsafe impl<T: Send> Sync for Mutex<T> {}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self {
            raw: RawMutex::new(),
            value: UnsafeCell::new(value),
        }
    }

    /// Panics if this thread already holds the mutex.
    pub fn lock(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<MutexGuard<'_, T>, TimedOut> {
        self.raw.lock(deadline, false)?;
        Ok(MutexGuard {
            mutex: self,
            _thread: PhantomData,
        })
    }
}

/// Unlocks the mutex when dropped. It cannot move to another thread.
pub struct MutexGuard<'a, T> {
    mutex: &'a Mutex<T>,
    _thread: PhantomData<*mut ()>,
}

impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: this thread holds the mutex while the guard exists.
        unsafe { &*self.mutex.value.get() }
    }
}

impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above, and the guard is borrowed mutably.
        unsafe { &mut *self.mutex.value.get() }
    }
}

impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        self.mutex.raw.unlock();
    }
}

/// A mutex that its holder may lock again. It protects no data itself, because two locks
/// in one thread would give two mutable references. Made for the radio driver.
pub struct RecursiveMutex(RawMutex);

impl RecursiveMutex {
    #[allow(clippy::new_without_default, reason = "belongs in a static")]
    pub const fn new() -> Self {
        Self(RawMutex::new())
    }

    pub fn lock(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut> {
        self.0.lock(deadline, true)
    }

    /// Panics if this thread does not hold the mutex.
    pub fn unlock(&self, _cx: &ThreadCx) {
        self.0.unlock();
    }
}

/// The queue was full. Gives the item back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full<T>(pub T);

struct Ring<T, const N: usize> {
    items: [MaybeUninit<T>; N],
    first: usize,
    count: usize,
}

/// A first-in, first-out queue with room for `N` items.
pub struct Queue<T, const N: usize>(Locked<Ring<T, N>>);

impl<T: Send, const N: usize> Queue<T, N> {
    #[allow(clippy::new_without_default, reason = "belongs in a static")]
    pub const fn new() -> Self {
        assert!(N > 0);
        let items = [const { MaybeUninit::uninit() }; N];
        Self(Locked::new(Ring {
            items,
            first: 0,
            count: 0,
        }))
    }

    /// Gives the item back if there was no room in time.
    pub fn send(&self, _cx: &ThreadCx, item: T, deadline: Deadline) -> Result<(), Full<T>> {
        let mut item = Some(item);
        wait_for(self.senders(), deadline, |core| {
            item = self.push(core, item.take()?).err().map(|full| full.0);
            item.is_none().then_some(())
        })
        .map_err(|TimedOut| Full(item.expect("an item that was not sent is still here")))
    }

    pub fn receive(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<T, TimedOut> {
        wait_for(self.receivers(), deadline, |core| self.pop(core))
    }

    pub fn try_send(&self, _cx: &IsrCx, item: T) -> Result<(), Full<T>> {
        with(|core| self.push(core, item))
    }

    pub fn try_receive(&self, _cx: &IsrCx) -> Option<T> {
        with(|core| self.pop(core))
    }

    pub fn len(&self) -> usize {
        with(|core| self.0.get(core).count)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    // Senders and receivers wait on two addresses inside the queue.
    fn receivers(&self) -> usize {
        address(self)
    }
    fn senders(&self) -> usize {
        address(self) + 1
    }

    fn push(&self, core: &mut Core, item: T) -> Result<(), Full<T>> {
        let ring = self.0.get(core);
        if ring.count == N {
            return Err(Full(item));
        }
        ring.items[(ring.first + ring.count) % N].write(item);
        ring.count += 1;
        core.wake_first(self.receivers());
        Ok(())
    }

    fn pop(&self, core: &mut Core) -> Option<T> {
        let ring = self.0.get(core);
        if ring.count == 0 {
            return None;
        }
        // SAFETY: `count` items from `first` on are filled, and this one is now taken out.
        let item = unsafe { ring.items[ring.first].assume_init_read() };
        ring.first = (ring.first + 1) % N;
        ring.count -= 1;
        core.wake_first(self.senders());
        Some(item)
    }
}

impl<T, const N: usize> Drop for Queue<T, N> {
    fn drop(&mut self) {
        let ring = self.0.0.get_mut();
        for i in 0..ring.count {
            // SAFETY: as in `pop`, and nobody else can reach the queue any more.
            unsafe { ring.items[(ring.first + i) % N].assume_init_drop() };
        }
    }
}

/// Which bits a thread waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Any(u32),
    All(u32),
}

impl Wait {
    /// The bits of `set` that end this wait, if they do.
    pub(crate) fn met_by(self, set: u32) -> Option<u32> {
        match self {
            Wait::Any(bits) => (set & bits != 0).then_some(set & bits),
            Wait::All(bits) => (set & bits == bits).then_some(bits),
        }
    }
}

/// 32 flags that threads can wait for.
pub struct EventFlags(Locked<u32>);

impl EventFlags {
    #[allow(clippy::new_without_default, reason = "belongs in a static")]
    pub const fn new() -> Self {
        Self(Locked::new(0))
    }

    pub fn set(&self, _cx: &ThreadCx, bits: u32) {
        let more = act(|core| {
            let more = self.set_in(core, bits);
            core.busy = more;
            more
        });
        // The others wake one at a time, so that interrupts do not have to wait for all.
        if more {
            while with(|core| core.wake_marked(self.marked())) {}
            act(|core| core.busy = false);
        }
    }

    pub fn set_from_isr(&self, _cx: &IsrCx, bits: u32) {
        let mut more = with(|core| self.set_in(core, bits));
        while more {
            more = with(|core| core.wake_marked(self.marked()));
        }
    }

    pub fn clear(&self, bits: u32) {
        with(|core| *self.0.get(core) &= !bits);
    }

    pub fn get(&self) -> u32 {
        with(|core| *self.0.get(core))
    }

    /// Returns the bits that ended the wait. They stay set until somebody clears them. A
    /// wait that they ended stays ended, even if they are cleared before this thread runs.
    pub fn wait(&self, _cx: &ThreadCx, wait: Wait, deadline: Deadline) -> Result<u32, TimedOut> {
        let ready = act(|core| {
            if let Some(got) = wait.met_by(*self.0.get(core)) {
                return Ok(Some(got));
            }
            if deadline.passed() {
                return Err(TimedOut);
            }
            let me = core.current().expect("a thread is running");
            core.slots[me.index as usize].flags = wait;
            core.block(address(self), deadline.0, None);
            Ok(None)
        })?;
        if let Some(got) = ready {
            return Ok(got);
        }
        with(|core| {
            let me = core.current().expect("a thread is running");
            if core.timed_out() {
                Err(TimedOut)
            } else {
                Ok(core.slots[me.index as usize].got)
            }
        })
    }

    /// What threads wait for once their flags are there: an address inside this object.
    fn marked(&self) -> usize {
        address(self) + 1
    }

    /// Returns whether [`Core::wake_marked`] has more to do.
    fn set_in(&self, core: &mut Core, bits: u32) -> bool {
        let flags = self.0.get(core);
        *flags |= bits;
        let set = *flags;
        core.answer_flags(address(self), set, self.marked())
    }
}
