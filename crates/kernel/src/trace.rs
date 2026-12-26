//! Records what the scheduler does. Only with the feature `trace`, because it makes every
//! critical section a little longer.

use crate::thread::with;

const LENGTH: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The thread started to run.
    Run,
    /// It waits for something.
    Block,
    /// It can run again.
    Wake,
    /// Its priority is now this, by request or by inheritance.
    Priority(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// From the port's fastest counter, which may wrap.
    pub at: u32,
    /// The thread, as for [`crate::info`].
    pub thread: u8,
    pub event: Event,
}

pub(crate) struct Trace {
    entries: [Entry; LENGTH],
    /// How many were recorded. Later ones replace the oldest.
    count: usize,
    on: bool,
}

impl Trace {
    pub const fn new() -> Self {
        let empty = Entry {
            at: 0,
            thread: 0,
            event: Event::Run,
        };
        Self {
            entries: [empty; LENGTH],
            count: 0,
            on: false,
        }
    }

    pub fn add(&mut self, thread: u8, event: Event) {
        if self.on {
            // SAFETY: reading a counter has no conditions.
            let at = unsafe { crate::port::auris_port_cycles() };
            self.entries[self.count % LENGTH] = Entry { at, thread, event };
            self.count += 1;
        }
    }
}

/// Forgets the old trace and records a new one.
pub fn start() {
    with(|core| {
        core.trace.count = 0;
        core.trace.on = true;
    });
}

pub fn stop() {
    with(|core| core.trace.on = false);
}

/// The recorded entries, oldest first. Stop the trace before reading it.
pub fn entries() -> impl Iterator<Item = Entry> {
    let count = with(|core| core.trace.count);
    (count.saturating_sub(LENGTH)..count).map(|n| with(|core| core.trace.entries[n % LENGTH]))
}
