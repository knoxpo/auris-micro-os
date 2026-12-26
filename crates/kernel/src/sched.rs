//! The scheduler's data and rules, without any chip access or `unsafe`.
//!
//! Every thread that can run, including the one running, is in the list for its priority.
//! The thread to run is always the first in the highest list that is not empty.
//!
//! A blocked thread records the address of what it waits for. Finding the waiters of an
//! object means looking at every thread, which is cheap because there are at most
//! [`MAX_THREADS`], and it leaves nothing to clean up when a wait times out.

use crate::{port, time::Duration};

/// Includes the idle thread.
pub const MAX_THREADS: usize = 32;
/// How long threads of equal priority run before taking turns.
pub const SLICE: Duration = Duration::from_millis(10);

const NONE: u8 = u8::MAX;
const PRIORITIES: usize = 32;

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
        generation: 0,
        base: 0,
        level: 0,
        next: NONE,
        previous: NONE,
        owner: NONE,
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

/// The numbers of the bits that are set.
fn bits(mut set: u32) -> impl Iterator<Item = u8> {
    core::iter::from_fn(move || {
        let lowest = (set != 0).then(|| set.trailing_zeros() as u8)?;
        set &= set - 1;
        Some(lowest)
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
    /// The alarm the port has now.
    pub alarm: u64,
    /// Whether the next alarm may have changed since it was last worked out.
    pub alarm_stale: bool,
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
            order: 0,
            since: 0,
            alarm: u64::MAX,
            alarm_stale: true,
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
        self.alarm_stale = true;
        self.blocked &= !(1 << index);
        self.slots[index as usize].state = State::Free;
        self.slots[index as usize].owner = NONE;
        if owner != NONE {
            self.inherit(owner);
        }
    }

    /// Takes the running thread off its list until something wakes it.
    pub fn block(&mut self, on: usize, until: u64, owner: Option<ThreadId>) {
        let index = self.current;
        self.unlink(index);
        self.blocked |= 1 << index;
        self.order = self.order.wrapping_add(1);
        let slot = &mut self.slots[index as usize];
        slot.state = State::Blocked { on, until };
        slot.order = self.order;
        slot.timed_out = false;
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
        self.blocked &= !(1 << index);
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

    /// The waiter for `on` that goes first: highest priority, then longest wait.
    pub fn first_waiter(&self, on: usize) -> Option<u8> {
        let mut best: Option<u8> = None;
        for index in bits(self.blocked) {
            let slot = &self.slots[index as usize];
            if !matches!(slot.state, State::Blocked { on: o, .. } if o == on) {
                continue;
            }
            let better = best.is_none_or(|b| {
                let b = &self.slots[b as usize];
                slot.level > b.level
                    || slot.level == b.level && (slot.order.wrapping_sub(b.order) as i32) < 0
            });
            if better {
                best = Some(index);
            }
        }
        best
    }

    pub fn wake_first(&mut self, on: usize) -> Option<ThreadId> {
        let index = self.first_waiter(on)?;
        self.wake(index, false);
        Some(self.id(index))
    }

    pub fn wake_all(&mut self, on: usize) {
        while self.wake_first(on).is_some() {}
    }

    /// Gives a mutex to its first waiter, and points the other waiters at the new holder.
    pub fn hand_over(&mut self, on: usize, from: ThreadId) -> Option<ThreadId> {
        let next = self.first_waiter(on);
        if let Some(next) = next {
            for index in bits(self.blocked) {
                let slot = &mut self.slots[index as usize];
                if matches!(slot.state, State::Blocked { on: o, .. } if o == on) {
                    slot.owner = next;
                }
            }
            self.slots[next as usize].owner = NONE;
            self.wake(next, false);
            self.inherit(next);
        }
        self.inherit(from.index);
        next.map(|n| self.id(n))
    }

    /// Wakes every thread whose deadline has passed.
    pub fn expire(&mut self, now: u64) {
        for index in bits(self.blocked) {
            if matches!(self.slots[index as usize].state, State::Blocked { until, .. } if until <= now)
            {
                self.wake(index, true);
            }
        }
    }

    /// Ends the running thread's turn, if others share its priority.
    pub fn give_way(&mut self) {
        let index = self.current;
        if self.slots[index as usize].state == State::Ready {
            self.unlink(index);
            self.push(index);
        }
    }

    pub fn switch_due(&mut self) -> bool {
        self.pick() != self.current
    }

    /// Makes the thread that should run the current one.
    pub fn switch(&mut self, old_stack: usize) -> usize {
        if self.current != NONE {
            self.slots[self.current as usize].stack_pointer = old_stack;
        }
        let next = self.pick();
        if next != self.current {
            let now = port::now();
            if self.current != NONE {
                // A thread that is preempted keeps the rest of its turn, not a new one.
                let old = &mut self.slots[self.current as usize];
                old.turn = old.turn.saturating_sub(now - self.since);
            }
            self.current = next;
            self.since = now;
            self.alarm_stale = true;
        }
        port::set_alarm(self);
        self.slots[next as usize].stack_pointer
    }

    /// The next time the kernel has something to do by itself.
    pub fn next_alarm(&self) -> u64 {
        let deadlines = bits(self.blocked).filter_map(|i| match self.slots[i as usize].state {
            State::Blocked { until, .. } => Some(until),
            _ => None,
        });
        let turn_end = (self.current != NONE && self.has_peer(self.current))
            .then(|| self.since + self.slots[self.current as usize].turn);
        deadlines.chain(turn_end).min().unwrap_or(u64::MAX)
    }

    /// Ends a turn that is over, then returns the thread that should run.
    fn pick(&mut self) -> u8 {
        let first = self.first[self.ready.ilog2() as usize];
        if first != self.current {
            return first;
        }
        // Reading the clock takes time, so only do it when it matters.
        if self.has_peer(first) {
            let now = port::now();
            if now >= self.since + self.slots[first as usize].turn {
                self.since = now;
                self.give_way();
            }
        }
        self.first[self.ready.ilog2() as usize]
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
            let inherited = bits(self.blocked)
                .map(|i| &self.slots[i as usize])
                .filter(|s| s.owner == index)
                .map(|s| s.level)
                .max()
                .unwrap_or(0);
            let slot = &self.slots[index as usize];
            let level = slot.base.max(inherited);
            if level == slot.level {
                return;
            }
            let owner = slot.owner;
            if slot.state == State::Ready {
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
        self.alarm_stale = true;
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
        self.alarm_stale = true;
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
        self.alarm_stale = true;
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
