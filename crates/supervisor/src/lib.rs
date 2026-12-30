//! Decides whether a program still works, independent of the chip.
//!
//! Each thread that matters has a [`CheckIn`] and calls it before its limit is over. A port runs a
//! [`Watch`] in its most urgent thread, feeds the hardware watchdog there, and resets the chip when
//! [`Watch::step`] says so. If that thread itself no longer runs, the hardware watchdog resets.
//!
//! No thread is started again alone. Threads share memory, and what one of them left behind may be
//! damaged.
#![no_std]
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris_kernel::{Duration, Instant, ThreadCx};

/// The sign of life of one thread. Belongs in a static.
///
/// It says that the thread goes around its loop, not that it does the right thing. So call it once
/// in the loop, and never from another thread or a timer.
pub struct CheckIn {
    thread: &'static str,
    limit_ms: u32,
    /// In milliseconds. It starts again from 0 after 49 days, so only differences count.
    last: AtomicU32,
    /// Since the supervisor started.
    seen: AtomicBool,
}

impl CheckIn {
    /// `thread` is the name for the record, and `limit` the longest time between two calls, from
    /// 10 ms to an hour. Leave room for the threads that are more urgent, and for an erase of flash.
    ///
    /// # Panics
    /// If the limit is outside of that. In a static, that is an error of the compiler:
    ///
    /// ```compile_fail,E0080
    /// use auris_supervisor::CheckIn;
    /// static ALIVE: CheckIn = CheckIn::new("sensor", auris_kernel::Duration::from_millis(5));
    /// ```
    pub const fn new(thread: &'static str, limit: Duration) -> Self {
        let ms = limit.as_micros() / 1000;
        assert!(
            ms >= 10 && ms <= 3_600_000,
            "the limit of a check-in is 10 ms to 1 hour"
        );
        Self {
            thread,
            limit_ms: ms as u32,
            last: AtomicU32::new(0),
            seen: AtomicBool::new(false),
        }
    }

    /// Says that the thread still works.
    pub fn check_in(&self, cx: &ThreadCx) {
        self.check_in_at(cx.now());
    }

    /// As [`check_in`](Self::check_in), with a clock of the caller.
    pub fn check_in_at(&self, now: Instant) {
        self.last.store(milliseconds(now), Relaxed);
        self.seen.store(true, Relaxed);
    }

    pub fn thread(&self) -> &'static str {
        self.thread
    }

    pub fn limit(&self) -> Duration {
        Duration::from_millis(self.limit_ms.into())
    }

    /// Negative if it is late.
    fn left(&self, now: u32) -> i32 {
        // The thread may have checked in just after `now` was read. Then this is above the limit.
        self.limit_ms as i32 - now.wrapping_sub(self.last.load(Relaxed)) as i32
    }
}

fn milliseconds(time: Instant) -> u32 {
    (time.as_micros() / 1000) as u32
}

/// A name for the record, and whether that part of the program works. It has to answer at once,
/// because it runs in the thread of the supervisor.
pub type Check = (&'static str, fn() -> bool);

/// What to watch. Belongs in a static.
pub struct Supervisor {
    threads: &'static [&'static CheckIn],
    checks: &'static [Check],
}

impl Supervisor {
    pub const fn new(threads: &'static [&'static CheckIn]) -> Self {
        Self {
            threads,
            checks: &[],
        }
    }

    /// The self-test after an update. All of these have to pass within [`TRIAL_LIMIT`], or the
    /// device goes back to the version before. They are asked only while a version is on trial.
    pub const fn self_test(mut self, checks: &'static [Check]) -> Self {
        self.checks = checks;
        self
    }
}

/// A new version runs at least this long before it counts as working.
pub const TRIAL: Duration = Duration::from_millis(5000);
/// A new version has this long to pass its self-test.
pub const TRIAL_LIMIT: Duration = Duration::from_millis(60_000);
/// The longest time between two steps.
pub const STEP: Duration = Duration::from_millis(1000);
/// How often a self-test is asked again.
const ASK_AGAIN_MS: u32 = 100;
/// Named in the record if the bootloader's flash did not take the confirmation.
const CONFIRMATION: &str = "confirmation";

/// What the port has to do now.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// All is well. Feed the watchdog, and come back after this time.
    Wait(Duration),
    /// This thread did not check in. Leave a record and reset.
    Late {
        thread: &'static str,
        limit: Duration,
    },
    /// The new version works. Feed the watchdog, confirm it, and call [`Watch::confirmed`] if that
    /// worked. Come back after this time. Until it has worked, this comes again.
    Confirm(Duration),
    /// This part of the new version did not work in time. Leave a record and reset.
    Failed(&'static str),
}

/// A running supervisor.
pub struct Watch {
    supervisor: &'static Supervisor,
    /// When the trial began, if this version is on trial.
    trial: Option<u32>,
    /// It was to be confirmed, and that did not work yet.
    tried: bool,
}

impl Watch {
    /// From now on, all threads have their whole limit until the first check-in.
    pub fn new(supervisor: &'static Supervisor, on_trial: bool, now: Instant) -> Self {
        let now = milliseconds(now);
        for thread in supervisor.threads {
            thread.last.store(now, Relaxed);
            thread.seen.store(false, Relaxed);
        }
        Self {
            supervisor,
            trial: on_trial.then_some(now),
            tried: false,
        }
    }

    /// The device was in a long sleep, in which no thread could run. All of them have their whole limit again.
    pub fn slept(&mut self, now: Instant) {
        for thread in self.supervisor.threads {
            thread.last.store(milliseconds(now), Relaxed);
        }
    }

    /// The bootloader knows now that this version works, so the trial is over.
    pub fn confirmed(&mut self) {
        self.trial = None;
    }

    pub fn step(&mut self, now: Instant) -> Step {
        let now = milliseconds(now);
        let mut wait = STEP.as_micros() as u32 / 1000;
        for thread in self.supervisor.threads {
            match thread.left(now) {
                ..=0 => {
                    return Step::Late {
                        thread: thread.thread,
                        limit: thread.limit(),
                    };
                }
                left => wait = wait.min(left as u32),
            }
        }
        if let Some(began) = self.trial {
            wait = wait.min(ASK_AGAIN_MS);
            let passed = Duration::from_millis(now.wrapping_sub(began).into());
            if passed >= TRIAL {
                let problem = self.not_ready();
                if problem.is_none() && !(self.tried && passed >= TRIAL_LIMIT) {
                    self.tried = true;
                    return Step::Confirm(Duration::from_millis(wait.into()));
                }
                if passed >= TRIAL_LIMIT {
                    return Step::Failed(problem.unwrap_or(CONFIRMATION));
                }
            }
        }
        Step::Wait(Duration::from_millis(wait.into()))
    }

    /// The first part that has not shown that it works.
    fn not_ready(&self) -> Option<&'static str> {
        let Supervisor { threads, checks } = self.supervisor;
        let silent = threads.iter().find(|thread| !thread.seen.load(Relaxed));
        let failing = || checks.iter().find(|(_, passes)| !passes());
        silent
            .map(|thread| thread.thread)
            .or_else(|| failing().map(|(name, _)| *name))
    }
}
