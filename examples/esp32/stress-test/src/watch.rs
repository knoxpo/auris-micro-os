//! Finds out what goes wrong. Before a thread waits, it notes what for and until when. An interrupt
//! from a second timer, which the kernel knows nothing about, looks for anyone who is overdue. So
//! a kernel that sleeps through a deadline cannot hide it.
//!
//! Every failure is a panic. It prints, keeps its message for the next start, and resets.

use core::{
    fmt::Debug,
    sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release},
    },
};

use auris_chip_esp32::{cpu, interrupt::Source, reset, second_timer, timer, watchdog};
use auris_kernel::{Deadline, Instant, Semaphore, ThreadCx, current_index};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::{
    faults::{self, Fault},
    work::{self, TASKS},
};

/// What went wrong.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// Woke before its time.
    Early,
    /// Woke, or was served, later than its limit.
    Late,
    /// Still waits although its time and its limit have passed.
    Overdue,
    /// Still waits although what it waits for is there.
    Lost,
    /// Something was lost or came twice.
    Count,
    /// Queue items came in the wrong order.
    Order,
    /// Shared data or a result is wrong.
    Data,
    /// A thread did not get its own priority back.
    Priority,
    /// Too little stack was left.
    Stack,
    /// Interrupts were masked for too long.
    Masked,
    /// The two clocks disagree.
    Clock,
}

pub fn fail(kind: Kind, who: &str, what: impl Debug, a: u32, b: u32) -> ! {
    panic!("stress: {kind:?}, {who}, {what:?}, {a}, {b}")
}

/// What a thread waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Doing {
    Nothing,
    Sleep,
    Permit,
    Lock,
    Send,
    Receive,
    Flags,
    Notification,
    Epoch,
}

impl Doing {
    fn from(number: u32) -> Self {
        use Doing::*;
        const ALL: [Doing; 9] = [
            Nothing,
            Sleep,
            Permit,
            Lock,
            Send,
            Receive,
            Flags,
            Notification,
            Epoch,
        ];
        ALL[number as usize % ALL.len()]
    }
}

/// How long a thread may wait for another one, in microseconds.
pub const PEER_LIMIT: u32 = 300_000;
/// How long an epoch may take. They last about 2 seconds.
pub const EPOCH_LIMIT: u32 = 10_000_000;
/// How late the interrupt of the second timer may come. It has level 3, so this is how long
/// anything masks interrupts or keeps flash busy.
pub const MASKED_LIMIT: u32 = 250;

/// One thread, and what it notes for the interrupt. Times are the lower half of the clock, which is
/// enough to compare times that are less than 35 minutes apart.
pub struct Task {
    pub name: &'static str,
    pub priority: u8,
    /// How late it may run after a deadline, in microseconds.
    pub limit: u32,
    pub role: fn(&mut Me),
    /// Starts its next epoch.
    pub go: Semaphore,
    doing: AtomicU32,
    due: AtomicU32,
    allowed: AtomicU32,
    /// The latest it ever was.
    pub worst: AtomicU32,
    pub waits: AtomicU32,
}

impl Task {
    pub const fn new(name: &'static str, priority: u8, limit: u32, role: fn(&mut Me)) -> Self {
        Self {
            name,
            priority,
            limit,
            role,
            go: Semaphore::new(0),
            doing: AtomicU32::new(0),
            due: AtomicU32::new(0),
            allowed: AtomicU32::new(0),
            worst: AtomicU32::new(0),
            waits: AtomicU32::new(0),
        }
    }

    /// If it waits for a mutex: the number of this wait.
    pub fn locking(&self) -> Option<u32> {
        self.does(Doing::Lock).then(|| self.waits.load(Relaxed))
    }

    /// Whether it waits for this, or is just about to, or has just done so.
    pub fn does(&self, doing: Doing) -> bool {
        self.doing.load(Acquire) == doing as u32
    }

    fn check(&self, now: u32) {
        let doing = self.doing.load(Acquire);
        let late = now.wrapping_sub(self.due.load(Relaxed)) as i32;
        let allowed = self.allowed.load(Relaxed);
        if doing != 0 && late > allowed as i32 {
            fail(
                Kind::Overdue,
                self.name,
                Doing::from(doing),
                late as u32,
                allowed,
            );
        }
    }
}

/// A small random generator (xorshift). The same start gives the same numbers.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32, epoch: u32, stream: u32) -> Self {
        let mut mixed = seed;
        for part in [epoch, stream] {
            mixed = (mixed ^ part).wrapping_mul(0x9E37_79B1);
            mixed ^= mixed >> 15;
        }
        Self(mixed.max(1))
    }

    /// Between the two, both included.
    pub fn pick(&mut self, from: u32, to: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        from + (u64::from(self.0) * u64::from(to - from + 1) >> 32) as u32
    }
}

/// The running thread, during one epoch.
pub struct Me<'a> {
    pub cx: &'a ThreadCx,
    pub task: &'static Task,
    pub epoch: u32,
    pub random: Random,
    /// A sum of all choices so far.
    pub choices: u32,
}

/// The longest that any thread waited for another one.
pub static LONGEST_PEER: AtomicU32 = AtomicU32::new(0);

pub fn raise_to(highest: &AtomicU32, value: u32) {
    highest.fetch_max(value, Relaxed);
}

impl Me<'_> {
    /// A choice. It must not depend on time, so that the same seed gives the same choices.
    pub fn pick(&mut self, from: u32, to: u32) -> u32 {
        let choice = self.random.pick(from, to);
        self.choices = self.choices.rotate_left(5).wrapping_add(choice);
        choice
    }

    fn noted<R>(&self, doing: Doing, due: Instant, allowed: u32, wait: impl FnOnce() -> R) -> R {
        self.task.due.store(due.as_micros() as u32, Relaxed);
        self.task.allowed.store(allowed, Relaxed);
        self.task.doing.store(doing as u32, Release);
        let result = wait();
        self.task.doing.store(0, Release);
        self.task.waits.fetch_add(1, Relaxed);
        result
    }

    /// Fails if this is later than the thread's limit.
    pub fn check_late(&self, what: impl Debug, since: Instant) {
        let late = (self.cx.now() - since).as_micros() as u32;
        raise_to(&self.task.worst, late);
        if late > self.task.limit {
            fail(Kind::Late, self.task.name, what, late, self.task.limit);
        }
    }

    pub fn sleep_until(&self, until: Instant) {
        self.noted(Doing::Sleep, until, self.task.limit, || {
            self.cx.sleep_until(until)
        });
        if self.cx.now() < until {
            fail(Kind::Early, self.task.name, Doing::Sleep, 0, 0);
        }
        self.check_late(Doing::Sleep, until);
    }

    pub fn sleep(&self, us: u32) {
        self.sleep_until(self.cx.now() + micros(us));
    }

    /// Waits for at most this long. `None` means that the time was up.
    pub fn timed<R>(
        &self,
        doing: Doing,
        us: u32,
        wait: impl FnOnce(Deadline) -> Option<R>,
    ) -> Option<R> {
        let until = self.cx.now() + micros(us);
        let result = self.noted(doing, until, self.task.limit, || wait(Deadline::at(until)));
        if result.is_none() {
            work::TIMEOUTS.fetch_add(1, Relaxed);
            if self.cx.now() < until {
                fail(Kind::Early, self.task.name, doing, us, 0);
            }
        }
        self.check_late(doing, until);
        result
    }

    /// Waits for another thread, without a deadline for the kernel.
    pub fn peer<R>(&self, doing: Doing, wait: impl FnOnce(Deadline) -> R) -> R {
        let start = self.cx.now();
        let result = self.noted(doing, start, PEER_LIMIT, || wait(Deadline::NEVER));
        raise_to(&LONGEST_PEER, (self.cx.now() - start).as_micros() as u32);
        result
    }

    /// Waits for the other threads to start or end an epoch.
    pub fn epoch(&self, semaphore: &Semaphore) {
        self.noted(Doing::Epoch, self.cx.now(), EPOCH_LIMIT, || {
            semaphore.acquire(self.cx, Deadline::NEVER).unwrap()
        });
    }
}

pub fn micros(us: u32) -> auris_kernel::Duration {
    auris_kernel::Duration::from_micros(us.into())
}

/// How often the interrupt of the second timer came, how late it was at worst, and how often it
/// interrupted the idle thread.
pub static TICKS: AtomicU32 = AtomicU32::new(0);
pub static LATEST_TICK: AtomicU32 = AtomicU32::new(0);
pub static IDLE_TICKS: AtomicU32 = AtomicU32::new(0);
/// The number of the idle thread.
pub static IDLE: AtomicU32 = AtomicU32::new(u32::MAX);
/// The kernel's clock minus the second timer, and when the next interrupt is due. Lower halves.
static OFFSET: AtomicU32 = AtomicU32::new(0);
static DUE: AtomicU32 = AtomicU32::new(0);
static CHANCE: AtomicU32 = AtomicU32::new(1);

const WATCHDOG_SECONDS: u32 = 5;

/// Both clocks at the same moment. Fetching this code from flash can take a few microseconds in
/// between, so it tries again until it took none.
fn clocks() -> (u64, u64) {
    loop {
        let (first, second, again) =
            cpu::masked(|| (timer::now(), second_timer::now(), timer::now()));
        if again - first <= 1 {
            return (first, second);
        }
    }
}

/// Starts the interrupt. Call it last before the kernel starts.
pub fn start(seed: u32) {
    CHANCE.store(seed | 1, Relaxed);
    second_timer::start();
    let (first, second) = clocks();
    OFFSET.store((first - second) as u32, Relaxed);
    interrupt::connect(Source::SECOND_TIMER, Level::Three, on_tick);
    watchdog::start(WATCHDOG_SECONDS);
    DUE.store(second as u32 + 1_000, Relaxed);
    second_timer::set_alarm(second + 1_000);
}

fn on_tick() {
    let (kernel, now) = clocks();
    let late = (now as u32).wrapping_sub(DUE.load(Relaxed));
    raise_to(&LATEST_TICK, late);
    if late > MASKED_LIMIT {
        fail(Kind::Masked, "second timer", (), late, MASKED_LIMIT);
    }
    let offset = (kernel as u32).wrapping_sub(now as u32);
    let started = OFFSET.load(Relaxed);
    // The two do not count at the same instant. In the emulator, each new alarm costs the kernel's
    // clock a part of a microsecond.
    if !reset::emulated() && offset.wrapping_sub(started).wrapping_add(1) > 2 {
        fail(Kind::Clock, "kernel", (), offset, started);
    }

    let tick = TICKS.fetch_add(1, Relaxed);
    // A few threads each time keep this short. All of them take 8 times, so about 4 ms.
    for task in TASKS.iter().skip(tick as usize % 8).step_by(8) {
        task.check(kernel as u32);
    }
    if current_index().is_some_and(|index| index as u32 == IDLE.load(Relaxed)) {
        IDLE_TICKS.fetch_add(1, Relaxed);
        if faults::due(Fault::Alarm) {
            // Behind the kernel's back.
            timer::set_alarm(u64::MAX);
        }
    }

    // Before the next interrupt could wake whoever missed the last one.
    work::check_waiters();
    let mut chance = Random(CHANCE.load(Relaxed));
    work::raise(chance.pick(0, 3) as usize);
    let next = chance.pick(100, 900);
    CHANCE.store(chance.0, Relaxed);
    // Every failure ends in a panic, so whoever gets here has found all well.
    watchdog::feed();
    let next = now + u64::from(next);
    DUE.store(next as u32, Relaxed);
    second_timer::set_alarm(next);
}
