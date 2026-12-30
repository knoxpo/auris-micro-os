//! The scheduler's data and rules, without any chip access or `unsafe`.
//!
//! Every thread that can run, including the one running, is in the list for its priority.
//! The thread to run is always the first in the highest list that is not empty.
//!
//! A blocked thread records the address of what it waits for. Finding the waiters of an
//! object means looking at every thread, which is cheap because there are at most
//! [`MAX_THREADS`], and it leaves nothing to clean up when a wait times out.

use crate::{port, sync::Wait, time::Duration, window::FlashWindow};

/// Includes the idle thread.
pub const MAX_THREADS: usize = 32;
/// How long threads of equal priority run before taking turns.
pub const SLICE: Duration = Duration::from_millis(10);

const NONE: u8 = u8::MAX;
const PRIORITIES: usize = 32;

/// Where two counters start that wrap. Tests start them just before that.
const FIRST_ORDER: u32 = if cfg!(feature = "near-wraps") {
    // The test sleeps 9 times before its 8 waiters come.
    u32::MAX - 12
} else {
    0
};
const FIRST_GENERATION: u16 = if cfg!(feature = "near-wraps") {
    u16::MAX - 2
} else {
    0
};

/// 1 to 31. A higher number wins, and 0 is kept for the idle thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Priority(u8);

impl Priority {
    pub const MAX: Priority = Priority(PRIORITIES as u8 - 1);
    pub(crate) const IDLE: Priority = Priority(0);

    /// Panics if `level` is not 1 to 31. In a constant, that is a compile error.
    pub const fn new(level: u8) -> Self {
        assert!(
            level >= 1 && level < PRIORITIES as u8,
            "a priority is 1 to 31"
        );
        Self(level)
    }

    pub const fn level(self) -> u8 {
        self.0
    }
}

/// Names a thread. A number that is used again gets a new generation, so an old name
/// never reaches the wrong thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadId {
    pub(crate) index: u8,
    generation: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Free,
    Ready,
    /// Waits for the object at `on`, or only for time if `on` is 0.
    Blocked {
        on: usize,
        until: u64,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct Slot {
    pub state: State,
    generation: u16,
    /// The priority that was asked for.
    base: u8,
    /// The priority in force, which is higher while a more urgent thread waits for a
    /// mutex that this one holds.
    level: u8,
    next: u8,
    previous: u8,
    /// While blocked on a mutex, the thread that holds it.
    owner: u8,
    /// Mutexes this thread holds.
    pub held: u32,
    /// While blocked on event flags, the bits it waits for.
    pub flags: Wait,
    /// The flags that ended the last wait.
    pub got: u32,
    /// Whether the last wait ended because the deadline passed.
    timed_out: bool,
    /// Orders waiters of equal priority, first come first served.
    order: u32,
    /// What is left of this thread's turn when it started running, in microseconds.
    turn: u64,
    pub notified: u32,
    pub stack_pointer: usize,
    pub stack_bottom: usize,
    pub stack_size: usize,
    pub name: &'static str,
}

impl Slot {
    const FREE: Slot = Slot {
        state: State::Free,
        generation: FIRST_GENERATION,
        base: 0,
        level: 0,
        next: NONE,
        previous: NONE,
        owner: NONE,
        held: 0,
        flags: Wait::Any(0),
        got: 0,
        timed_out: false,
        order: 0,
        turn: 0,
        notified: 0,
        stack_pointer: 0,
        stack_bottom: 0,
        stack_size: 0,
        name: "",
    };
}

/// Records an event if the feature `trace` is on.
macro_rules! trace {
    ($core:ident, $thread:expr, $($event:tt)*) => {
        #[cfg(feature = "trace")]
        $core.trace.add($thread, crate::trace::Event::$($event)*)
    };
}

/// The bit of thread `index` in a set of threads. The first thread has the highest bit.
fn bit(index: u8) -> u32 {
    1 << 31 >> index
}

/// The threads in a set, first to last. It looks at one bit after the other, because
/// counting zeros takes about 25 instructions where the compiler has no single one for it,
/// as on the ESP32.
fn members(mut set: u32) -> impl Iterator<Item = u8> {
    let mut next = 0;
    core::iter::from_fn(move || {
        while set != 0 {
            let index = next;
            let found = set & 1 << 31 != 0;
            set <<= 1;
            next += 1;
            if found {
                return Some(index);
            }
        }
        None
    })
}

pub(crate) struct Core {
    pub slots: [Slot; MAX_THREADS],
    first: [u8; PRIORITIES],
    last: [u8; PRIORITIES],
    /// One bit per priority whose list is not empty.
    ready: u32,
    /// One bit per blocked thread, so that a search only looks at those.
    blocked: u32,
    current: u8,
    order: u32,
    /// When the running thread started running.
    since: u64,
    /// The running thread gave way, so its old turn is over and `since` no longer counts. The next
    /// choice of a thread reads the clock.
    gave_way: bool,
    /// The alarm the port has now.
    pub alarm: u64,
    /// No blocked thread has an earlier deadline. It is not worked out again when the
    /// thread it came from wakes early, which costs one alarm for nothing.
    deadline: u64,
    /// The running thread is in the middle of a kernel call that takes several critical
    /// sections, and must finish it before others run.
    pub busy: bool,
    pub started: bool,
    pub flash_listener: Option<fn(FlashWindow)>,
    /// In microseconds.
    pub longest_window: u64,
    #[cfg(feature = "trace")]
    pub trace: crate::trace::Trace,
}

impl Core {
    pub const fn new() -> Self {
        Self {
            slots: [Slot::FREE; MAX_THREADS],
            first: [NONE; PRIORITIES],
            last: [NONE; PRIORITIES],
            ready: 0,
            blocked: 0,
            current: NONE,
            order: FIRST_ORDER,
            since: 0,
            gave_way: false,
            alarm: u64::MAX,
            deadline: u64::MAX,
            busy: false,
            started: false,
            flash_listener: None,
            longest_window: 0,
            #[cfg(feature = "trace")]
            trace: crate::trace::Trace::new(),
        }
    }

    pub fn add(&mut self, name: &'static str, priority: Priority) -> Option<ThreadId> {
        let index = self.slots.iter().position(|s| s.state == State::Free)? as u8;
        let generation = self.slots[index as usize].generation.wrapping_add(1);
        self.slots[index as usize] = Slot {
            state: State::Ready,
            generation,
            base: priority.0,
            level: priority.0,
            name,
            ..Slot::FREE
        };
        self.push(index);
        Some(ThreadId { index, generation })
    }

    pub fn current(&self) -> Option<ThreadId> {
        (self.current != NONE).then(|| self.id(self.current))
    }

    pub fn id(&self, index: u8) -> ThreadId {
        ThreadId {
            index,
            generation: self.slots[index as usize].generation,
        }
    }

    pub fn exists(&self, id: ThreadId) -> bool {
        let slot = &self.slots[id.index as usize];
        slot.state != State::Free && slot.generation == id.generation
    }

    pub fn level(&self, id: ThreadId) -> Priority {
        Priority(self.slots[id.index as usize].level)
    }

    /// Changes the priority that was asked for. Inheritance still applies on top.
    pub fn set_priority(&mut self, id: ThreadId, priority: Priority) {
        self.slots[id.index as usize].base = priority.0;
        self.inherit(id.index);
    }

    /// Frees a thread's place. It must not run again.
    pub fn remove(&mut self, index: u8) {
        let owner = self.slots[index as usize].owner;
        if self.slots[index as usize].state == State::Ready {
            self.unlink(index);
        }
        self.blocked &= !bit(index);
        self.slots[index as usize].state = State::Free;
        self.slots[index as usize].owner = NONE;
        if owner != NONE {
            self.inherit(owner);
        }
    }

    /// Takes the running thread off its list until something wakes it.
    pub fn block(&mut self, on: usize, until: u64, owner: Option<ThreadId>) {
        let index = self.current;
        trace!(self, index, Block);
        self.unlink(index);
        self.blocked |= bit(index);
        self.order = self.order.wrapping_add(1);
        let slot = &mut self.slots[index as usize];
        slot.state = State::Blocked { on, until };
        slot.order = self.order;
        slot.timed_out = false;
        self.deadline = self.deadline.min(until);
        slot.owner = owner.map_or(NONE, |o| o.index);
        if let Some(owner) = owner {
            self.inherit(owner.index);
        }
    }

    /// Whether the running thread's last wait timed out.
    pub fn timed_out(&self) -> bool {
        self.slots[self.current as usize].timed_out
    }

    pub fn wake(&mut self, index: u8, timed_out: bool) {
        trace!(self, index, Wake);
        self.blocked &= !bit(index);
        let slot = &mut self.slots[index as usize];
        debug_assert!(matches!(slot.state, State::Blocked { .. }));
        slot.state = State::Ready;
        slot.timed_out = timed_out;
        let owner = core::mem::replace(&mut slot.owner, NONE);
        self.push(index);
        if owner != NONE {
            self.inherit(owner);
        }
    }

    /// The waiter for `on` that goes first, by priority and then by time, and the set of
    /// all its waiters.
    fn waiters(&self, on: usize) -> (Option<u8>, u32) {
        let mut all = 0;
        let mut best = NONE;
        let mut best_level = 0;
        let mut best_order = 0;
        for index in members(self.blocked) {
            let slot = &self.slots[index as usize];
            if !matches!(slot.state, State::Blocked { on: o, .. } if o == on) {
                continue;
            }
            all |= bit(index);
            if best == NONE
                || slot.level > best_level
                || slot.level == best_level && (slot.order.wrapping_sub(best_order) as i32) < 0
            {
                best = index;
                best_level = slot.level;
                best_order = slot.order;
            }
        }
        ((best != NONE).then_some(best), all)
    }

    pub fn wake_first(&mut self, on: usize) -> Option<ThreadId> {
        let index = self.waiters(on).0?;
        self.wake(index, false);
        Some(self.id(index))
    }

    /// Finds the waiters for `on` whose flags are now in `set` and gives them their answer,
    /// so clearing the flags before they run takes nothing away. A single one wakes at
    /// once. Several wait for `marked` instead, without a deadline, until
    /// [`Self::wake_marked`] wakes them. Returns whether there are several.
    pub fn answer_flags(&mut self, on: usize, set: u32, marked: usize) -> bool {
        let mut found = 0;
        let mut last = NONE;
        for index in members(self.blocked) {
            let slot = &mut self.slots[index as usize];
            if matches!(slot.state, State::Blocked { on: o, .. } if o == on)
                && let Some(got) = slot.flags.met_by(set)
            {
                slot.got = got;
                slot.state = State::Blocked {
                    on: marked,
                    until: u64::MAX,
                };
                found += 1;
                last = index;
            }
        }
        if found == 1 {
            self.wake(last, false);
        }
        found > 1
    }

    /// Wakes the marked thread that has waited longest. Returns whether there are more.
    pub fn wake_marked(&mut self, marked: usize) -> bool {
        let mut oldest: Option<(u8, u32)> = None;
        let mut more = false;
        for index in members(self.blocked) {
            let slot = &self.slots[index as usize];
            if !matches!(slot.state, State::Blocked { on, .. } if on == marked) {
                continue;
            }
            more = oldest.is_some();
            if oldest.is_none_or(|(_, order)| (slot.order.wrapping_sub(order) as i32) < 0) {
                oldest = Some((index, slot.order));
            }
        }
        if let Some((index, _)) = oldest {
            self.wake(index, false);
        }
        more
    }

    /// Gives a mutex to its first waiter. Returns the new holder, and whether others still
    /// wait. If so, [`Self::follow`] must point them at the new holder, and
    /// [`Self::settle`] must come last in any case.
    pub fn hand_over(&mut self, on: usize) -> Option<(ThreadId, bool)> {
        let (next, all) = self.waiters(on);
        let next = next?;
        self.slots[next as usize].owner = NONE;
        self.slots[next as usize].held += 1;
        // It was the most urgent waiter, so the others do not raise its priority.
        self.wake(next, false);
        Some((self.id(next), all != bit(next)))
    }

    /// Points the threads that wait for a mutex at its new holder.
    pub fn follow(&mut self, on: usize, holder: ThreadId) {
        for index in members(self.blocked) {
            let slot = &mut self.slots[index as usize];
            if matches!(slot.state, State::Blocked { on: o, .. } if o == on) {
                slot.owner = holder.index;
            }
        }
    }

    /// Takes away the priority that a thread had only for a mutex it has let go of.
    pub fn settle(&mut self, thread: ThreadId) {
        self.inherit(thread.index);
    }

    /// Wakes a few threads whose deadline has passed. Returns whether there may be more.
    /// Once there are none, [`Self::find_deadline`] must follow.
    pub fn expire_some(&mut self, now: u64) -> bool {
        /// Keeps the critical section short however many expire together.
        const AT_ONCE: usize = 4;
        let mut woken = 0;
        for index in members(self.blocked) {
            if matches!(self.slots[index as usize].state, State::Blocked { until, .. } if until <= now)
            {
                self.wake(index, true);
                woken += 1;
                if woken == AT_ONCE {
                    return true;
                }
            }
        }
        false
    }

    pub fn deadline_passed(&self, now: u64) -> bool {
        self.deadline <= now
    }

    pub fn find_deadline(&mut self) {
        let mut earliest = u64::MAX;
        for index in members(self.blocked) {
            if let State::Blocked { until, .. } = self.slots[index as usize].state
                && until < earliest
            {
                earliest = until;
            }
        }
        self.deadline = earliest;
    }

    /// Ends the running thread's turn, if others share its priority.
    pub fn give_way(&mut self) {
        let index = self.current;
        if self.slots[index as usize].state == State::Ready {
            self.gave_way = true;
            self.unlink(index);
            self.push(index);
        }
    }

    /// Whether the running thread may go on, rather than being blocked or gone.
    pub fn may_go_on(&self) -> bool {
        self.current != NONE && self.slots[self.current as usize].state == State::Ready
    }

    pub fn switch_due(&mut self) -> bool {
        !self.busy && self.pick() != self.current
    }

    /// Makes the thread that should run the current one.
    pub fn switch(&mut self, old_stack: usize) -> usize {
        if self.current != NONE {
            self.slots[self.current as usize].stack_pointer = old_stack;
        }
        let next = if self.busy { self.current } else { self.pick() };
        if next != self.current {
            let now = port::now();
            if self.current != NONE && !self.gave_way {
                // A thread that is preempted keeps the rest of its turn, not a new one.
                let old = &mut self.slots[self.current as usize];
                old.turn = old.turn.saturating_sub(now - self.since);
            }
            self.current = next;
            self.since = now;
            self.gave_way = false;
            trace!(self, next, Run);
        }
        port::set_alarm(self);
        self.slots[next as usize].stack_pointer
    }

    /// The next time the kernel has something to do by itself.
    pub fn next_alarm(&self) -> u64 {
        if self.current != NONE && !self.gave_way && self.has_peer(self.current) {
            let turn_end = self.since + self.slots[self.current as usize].turn;
            self.deadline.min(turn_end)
        } else {
            self.deadline
        }
    }

    /// Ends a turn that is over, then returns the thread that should run.
    fn pick(&mut self) -> u8 {
        let level = port::highest_bit(self.ready) as usize;
        let first = self.first[level];
        // Reading the clock takes time, so only do it when it matters.
        if first != self.current {
            return first;
        }
        if self.gave_way {
            // Nobody else wants to run, so its new turn begins.
            self.since = port::now();
            self.gave_way = false;
        } else if first != self.last[level]
            && port::now() >= self.since + self.slots[first as usize].turn
        {
            self.give_way();
        }
        self.first[level]
    }

    fn has_peer(&self, index: u8) -> bool {
        let slot = &self.slots[index as usize];
        let level = slot.level as usize;
        slot.state == State::Ready && self.first[level] != self.last[level]
    }

    /// Works out a thread's priority again, and that of the holders it waits for in turn.
    fn inherit(&mut self, start: u8) {
        let mut index = start;
        // A chain cannot be longer than the number of threads, even in a deadlock.
        for _ in 0..MAX_THREADS {
            let slot = &self.slots[index as usize];
            // Without a mutex there is nothing to inherit, and no need to search.
            let mut inherited = 0;
            if slot.held > 0 {
                for i in members(self.blocked) {
                    let waiter = &self.slots[i as usize];
                    if waiter.owner == index {
                        inherited = inherited.max(waiter.level);
                    }
                }
            }
            let level = slot.base.max(inherited);
            if level == slot.level {
                return;
            }
            let owner = slot.owner;
            let ready = slot.state == State::Ready;
            trace!(self, index, Priority(level));
            if ready {
                // The running thread keeps its turn when its priority changes.
                let running = index == self.current;
                self.unlink(index);
                self.slots[index as usize].level = level;
                if running {
                    self.push_first(index)
                } else {
                    self.push(index)
                }
            } else {
                self.slots[index as usize].level = level;
            }
            if owner == NONE {
                return;
            }
            index = owner;
        }
    }

    fn push(&mut self, index: u8) {
        let level = self.slots[index as usize].level as usize;
        let last = self.last[level];
        self.slots[index as usize].previous = last;
        self.slots[index as usize].next = NONE;
        if last == NONE {
            self.first[level] = index;
        } else {
            self.slots[last as usize].next = index;
        }
        self.last[level] = index;
        self.slots[index as usize].turn = SLICE.as_micros();
        self.ready |= 1 << level;
    }

    fn push_first(&mut self, index: u8) {
        let level = self.slots[index as usize].level as usize;
        let first = self.first[level];
        self.slots[index as usize].previous = NONE;
        self.slots[index as usize].next = first;
        if first == NONE {
            self.last[level] = index;
        } else {
            self.slots[first as usize].previous = index;
        }
        self.first[level] = index;
        self.ready |= 1 << level;
    }

    fn unlink(&mut self, index: u8) {
        let Slot {
            level,
            next,
            previous,
            ..
        } = self.slots[index as usize];
        let level = level as usize;
        if previous == NONE {
            self.first[level] = next;
        } else {
            self.slots[previous as usize].next = next;
        }
        if next == NONE {
            self.last[level] = previous;
        } else {
            self.slots[next as usize].previous = previous;
        }
        if self.first[level] == NONE {
            self.ready &= !(1 << level);
        }
    }
}

// Down here, because the messages of a panic hold line numbers.
impl Core {
    /// Whether no thread but the running one and the idle one is ready.
    pub fn is_alone(&self) -> bool {
        let Some(current) = self.current() else {
            return false;
        };
        let level = self.slots[current.index as usize].level;
        self.ready & !(1 | 1 << level) == 0 && !self.has_peer(current.index)
    }
}
