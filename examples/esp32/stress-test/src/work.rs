//! What the threads do. In each epoch, every thread does a fixed number of random things and then
//! waits for the next epoch. So at the end nothing is under way, and all counts must be exact.

use core::{
    hint::black_box,
    sync::atomic::{
        AtomicBool, AtomicU32,
        Ordering::{AcqRel, Relaxed},
    },
};

use auris_boot::Flash;
use auris_chip_esp32::{LAYOUT, cpu, flash::RomFlash, interrupt::Source, timer};
use auris_kernel::*;
use auris_kernel_esp32::{flash::WindowedFlash, in_interrupt};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::{
    faults::{self, Fault},
    watch::{Doing, Kind, Me, Random, Task, fail, micros, raise_to},
};

/// The epoch that runs now, from 1.
pub static EPOCH: AtomicU32 = AtomicU32::new(0);
pub static SEED: AtomicU32 = AtomicU32::new(0);
pub static TIMEOUTS: AtomicU32 = AtomicU32::new(0);
pub static CHOICES: AtomicU32 = AtomicU32::new(0);
/// Every thread is done with its epoch and only sleeps.
pub static QUIET: AtomicBool = AtomicBool::new(false);
static DONE: Semaphore = Semaphore::new(0);

const WORKERS: usize = 26;
/// The last two are not part of the epochs. They are in `main.rs`.
pub const CONTROL: usize = WORKERS;
pub const STATUS: usize = WORKERS + 1;
const TAKERS: [usize; 2] = [5, 6];
const SENDERS: [usize; 2] = [10, 11];
const RECEIVER: usize = 12;
const NOTIFIER: usize = 17;
const ANSWERER: usize = 18;
const HANDLER_1: usize = 21;
const HANDLER_2: usize = 22;
const HANDLER_3: usize = 23;

/// Name, priority, how many microseconds it may run late, and its work.
/// The limits are about 3 to 5 times the worst of two runs of half an hour, or more for short times.
pub static TASKS: [Task; WORKERS + 2] = [
    Task::new("sleep 1", 31, 300, |me| sleeper(me, 700, 5_000)),
    Task::new("sleep 2", 20, 500, |me| sleeper(me, 80, 40_000)),
    Task::new("sleep 3", 10, 8_000, together),
    Task::new("sleep 4", 4, 120_000, other_priority),
    Task::new("give", 8, 10_000, give),
    Task::new("take 1", 9, 10_000, take),
    Task::new("take 2", 7, 12_000, take),
    Task::new("lock 1", 5, 150_000, lock),
    Task::new("lock 2", 12, 8_000, lock),
    Task::new("lock 3", 18, 4_000, lock),
    Task::new("send 1", 11, 10_000, |me| send(me, 0)),
    Task::new("send 2", 6, 50_000, |me| send(me, 1)),
    Task::new("receive", 9, 10_000, receive),
    Task::new("flags", 10, 10_000, set_flags),
    Task::new("flag 1", 14, 10_000, |me| wait_flags(me, 0)),
    Task::new("flag 2", 14, 10_000, |me| wait_flags(me, 1)),
    Task::new("flag 3", 3, 120_000, |me| wait_flags(me, 2)),
    Task::new("notify", 7, 12_000, notify),
    Task::new("answer", 16, 5_000, answer),
    Task::new("compute 1", 6, 40_000, compute),
    Task::new("compute 2", 6, 40_000, compute),
    Task::new("handler 1", 17, 8_000, after_handler_1),
    Task::new("handler 2", 15, 8_000, after_handler_2),
    Task::new("handler 3", 19, 4_000, after_handler_3),
    Task::new("flash", 3, 120_000, read_flash),
    Task::new("restart", 4, 120_000, restart),
    Task::new("control", 2, 100_000, |_| ()),
    Task::new("status", 1, 200_000, |_| ()),
];

/// Of each task. Only `main` writes it, before the kernel starts.
static mut IDS: [Option<ThreadId>; WORKERS + 2] = [None; WORKERS + 2];

/// # Safety
/// Only before the kernel and interrupts start.
pub unsafe fn set_id(task: usize, id: ThreadId) {
    // SAFETY: promised by the caller.
    unsafe { IDS[task] = Some(id) };
}

fn id_of(task: usize) -> ThreadId {
    // SAFETY: nobody writes it any more.
    unsafe { IDS[task] }.expect("main has started all tasks")
}

/// The life of every worker.
pub fn worker(cx: &ThreadCx, number: usize) -> ! {
    let task = &TASKS[number];
    loop {
        let mut me = Me {
            cx,
            task,
            epoch: 0,
            random: Random::new(0, 0, 0),
            choices: 0,
        };
        me.epoch(&task.go);
        me.epoch = EPOCH.load(Relaxed);
        me.random = Random::new(SEED.load(Relaxed), me.epoch, number as u32);
        (task.role)(&mut me);
        let sum = me.choices.wrapping_mul(number as u32 * 2 + 1);
        CHOICES.fetch_add(sum, Relaxed);
        DONE.release(cx);
    }
}

/// Runs one epoch and returns when all is quiet and every count was right.
pub fn epoch(me: &mut Me) {
    me.epoch = EPOCH.fetch_add(1, Relaxed) + 1;
    GIVEN.store(0, Relaxed);
    RELEASED.store(0, Relaxed);
    TAKEN.store(0, Relaxed);
    RAISES_LEFT.iter().for_each(|n| n.store(RAISES, Relaxed));
    TASKS[..WORKERS].iter().for_each(|task| {
        task.go.release(me.cx);
    });
    (0..WORKERS).for_each(|_| me.epoch(&DONE));
    // This thread is less urgent than all workers, so each of them waits by now.
    check_counts(me);
    if faults::due(Fault::Masked) {
        cpu::masked(|| {
            let end = timer::now() + 2_000;
            while timer::now() < end {}
        });
    }
    QUIET.store(true, Relaxed);
    me.sleep(20_000);
    QUIET.store(false, Relaxed);
}

fn check_counts(me: &Me) {
    let same = |what: &str, a: u32, b: u32| {
        if a != b {
            fail(Kind::Count, what, me.epoch, a, b);
        }
    };
    let none = |what: &str, left: bool| same(what, left.into(), 0);
    let read = |n: &AtomicU32| n.load(Relaxed);
    same("permits", read(&GIVEN), read(&TAKEN));
    none("permits left", PERMITS.try_acquire());
    none("items left", !ITEMS.is_empty());
    none("answers left", ANSWERS.try_acquire());
    none("flags left", FLAGS.get() != 0);
    none("ended threads left", ENDED.try_acquire());
    let shared = SHARED.lock(me.cx, Deadline::NOW);
    let Ok(shared) = shared else {
        fail(Kind::Count, "a mutex is still locked", me.epoch, 0, 0)
    };
    same("shared data", shared.first, shared.second);
    same("locks", shared.first, read(&LOCKS));
    drop(shared);
    for level in 0..3 {
        same("interrupts", read(&RAISED[level]), read(&HANDLED[level]));
    }
    same("handler 1", read(&HANDLED[0]), read(&SERVED[0]));
    let served = read(&SERVED[1]).wrapping_add(read(&NO_ROOM));
    same("handler 2", read(&HANDLED[1]), served);
    // Handler 3 has no such count, because several of its interrupts may give one signal.
    for (number, task) in TASKS.iter().enumerate() {
        let level = id_of(number).priority().map_or(0, |p| p.level());
        if level != task.priority {
            fail(
                Kind::Priority,
                task.name,
                me.epoch,
                level.into(),
                task.priority.into(),
            );
        }
    }
}

/// Finds a thread that still waits although what it waits for is there, so its wake-up got lost.
/// The next one would wake it and hide that. Called by the second timer's interrupt, which nothing
/// that calls the kernel can interrupt.
pub fn check_waiters() {
    let check = |waiters: &[usize], doing: Doing, there: u32| {
        // The kernel wakes one thread for each. Those may not have run yet.
        let awake = waiters.iter().filter(|&&n| !id_of(n).is_blocked()).count() as u32;
        let left = waiters
            .iter()
            .find(|&&n| TASKS[n].does(doing) && id_of(n).is_blocked());
        if let Some(&left) = left
            && there > awake
        {
            fail(Kind::Lost, TASKS[left].name, doing, there, awake);
        }
    };
    // All counts are written after the call into the kernel, so none is ahead of it.
    let missing = |given: &AtomicU32, taken: &AtomicU32| {
        given.load(Relaxed).saturating_sub(taken.load(Relaxed))
    };
    check(&TAKERS, Doing::Permit, missing(&RELEASED, &TAKEN));
    let items = ITEMS.len() as u32;
    check(&[RECEIVER], Doing::Receive, items);
    check(&SENDERS, Doing::Send, ITEMS_ROOM as u32 - items);
    check(
        &[HANDLER_1],
        Doing::Permit,
        missing(&SIGNALLED[0], &SERVED[0]),
    );
    check(
        &[HANDLER_2],
        Doing::Receive,
        missing(&SIGNALLED[1], &SERVED[1]),
    );
    let signals = missing(&SIGNALLED[2], &SERVED[2]);
    check(&[HANDLER_3], Doing::Notification, signals);
    check(&[HANDLER_3], Doing::Flags, signals);
}

// Sleeping.

fn sleeper(me: &mut Me, times: u32, longest: u32) {
    for _ in 0..times {
        let us = me.pick(50, longest);
        me.sleep(us);
    }
}

/// Wakes at whole milliseconds, so often at the same moment as others.
fn together(me: &mut Me) {
    for _ in 0..80 {
        let ms = me.pick(1, 40);
        let now = me.cx.now().as_micros() / 1000;
        me.sleep_until(Instant::from_micros((now + u64::from(ms)) * 1000));
    }
}

fn other_priority(me: &mut Me) {
    for _ in 0..80 {
        let (us, level) = (me.pick(50, 40_000), me.pick(4, 12));
        me.cx.id().set_priority(me.cx, Priority::new(level as u8));
        me.sleep(us);
        me.cx
            .id()
            .set_priority(me.cx, Priority::new(me.task.priority));
    }
}

// A semaphore whose waits often time out at about the moment of a release.

static PERMITS: Semaphore = Semaphore::new(0);
const PER_EPOCH: u32 = 600;
static GIVEN: AtomicU32 = AtomicU32::new(0);
/// The same, but counted after the release.
static RELEASED: AtomicU32 = AtomicU32::new(0);
static TAKEN: AtomicU32 = AtomicU32::new(0);
static GIVEN_AT: AtomicU32 = AtomicU32::new(0);

/// The lower half of the clock.
fn now(cx: &ThreadCx) -> u32 {
    cx.now().as_micros() as u32
}

fn give(me: &mut Me) {
    let mut left = PER_EPOCH;
    while left > 0 {
        let (us, count) = (me.pick(0, 11_000), me.pick(1, 3).min(left));
        me.sleep(us);
        for _ in 0..count {
            GIVEN_AT.store(now(me.cx), Relaxed);
            GIVEN.fetch_add(1, Relaxed);
            if faults::due(Fault::Permit) {
                continue;
            }
            if !faults::due(Fault::LostTimedPermit) && !PERMITS.release(me.cx) {
                fail(Kind::Count, "the semaphore is full", (), left, 0);
            }
            RELEASED.fetch_add(1, Relaxed);
        }
        left -= count;
    }
}

fn take(me: &mut Me) {
    for _ in 0..PER_EPOCH / 2 {
        let us = me.pick(50, 12_000);
        while me
            .timed(Doing::Permit, us, |d| PERMITS.acquire(me.cx, d).ok())
            .is_none()
        {
            let until = now(me.cx);
            let (given, at) = (GIVEN.load(Relaxed), GIVEN_AT.load(Relaxed));
            let age = until.wrapping_sub(at);
            // Whoever waits gets a permit at its release. So none can have been there before.
            if PERMITS.try_acquire() {
                if given == GIVEN.load(Relaxed) && age as i32 > me.task.limit as i32 {
                    fail(Kind::Late, me.task.name, "a permit was left", age, given);
                }
                break;
            }
            let taken = TAKEN.load(Relaxed);
            if given == PER_EPOCH && taken < given && age as i32 > 200_000 {
                fail(Kind::Count, "permits", me.epoch, given, taken);
            }
        }
        TAKEN.fetch_add(1, AcqRel);
    }
}

// Two mutexes.

struct Shared {
    first: u32,
    second: u32,
}
static SHARED: Mutex<Shared> = Mutex::new(Shared {
    first: 0,
    second: 0,
});
static AGAIN: RecursiveMutex = RecursiveMutex::new();
static LOCKS: AtomicU32 = AtomicU32::new(0);

/// Whoever holds a mutex and runs must have at least the priority of everyone who waits for it.
fn check_inherited(me: &Me) {
    for other in &TASKS {
        let before = other.locking();
        let level = me.cx.id().priority().unwrap().level();
        // Only a wait that lasted all the time counts.
        if before.is_some() && other.locking() == before && level < other.priority {
            let (a, b) = (level.into(), other.priority.into());
            fail(Kind::Priority, me.task.name, "while others wait", a, b);
        }
    }
}

fn lock(me: &mut Me) {
    for _ in 0..120 {
        let (us, inside) = (me.pick(50, 25_000), me.pick(1, 300));
        let (how, wait) = (me.pick(0, 3), me.pick(50, 3_000));
        if me.pick(0, 1) == 0 {
            me.sleep(us);
        } else {
            // All three meet here, the least urgent one first, so that the others have to wait.
            let meeting = (me.cx.now().as_micros() + u64::from(us)) / 10_000 * 10_000 + 10_000;
            let after = u32::from(me.task.priority) * 10;
            me.sleep_until(Instant::from_micros(meeting) + micros(after));
        }
        if how == 0 {
            // The recursive one first, so that a chain of holders can form.
            me.peer(Doing::Lock, |d| AGAIN.lock(me.cx, d)).unwrap();
            AGAIN.lock(me.cx, Deadline::NOW).unwrap();
        }
        let start = me.cx.now();
        let shared = if how == 1 {
            me.timed(Doing::Lock, wait, |d| SHARED.lock(me.cx, d).ok())
        } else {
            me.peer(Doing::Lock, |d| SHARED.lock(me.cx, d).ok())
        };
        if let Some(mut shared) = shared {
            me.check_late(Doing::Lock, start);
            if shared.first != shared.second {
                let (a, b) = (shared.first, shared.second);
                fail(Kind::Data, me.task.name, "two holders at once", a, b);
            }
            shared.first = shared.first.wrapping_add(1);
            crunch(inside, inside * 20);
            check_inherited(me);
            shared.second = shared.second.wrapping_add(1);
            LOCKS.fetch_add(1, Relaxed);
        }
        if how == 0 {
            AGAIN.unlock(me.cx);
            AGAIN.unlock(me.cx);
        }
        let level = me.cx.id().priority().unwrap().level();
        if level != me.task.priority {
            let (a, b) = (level.into(), me.task.priority.into());
            fail(Kind::Priority, me.task.name, "after unlocking", a, b);
        }
    }
}

// Numbered items in a queue that is sometimes full and sometimes empty.

#[derive(Clone, Copy)]
struct Item {
    from: usize,
    number: u32,
    sent: u32,
}
const ITEMS_ROOM: usize = 4;
static ITEMS: Queue<Item, ITEMS_ROOM> = Queue::new();
const ITEMS_EACH: u32 = 200;

fn send(me: &mut Me, from: usize) {
    for n in 0..ITEMS_EACH {
        let (us, how) = (me.pick(0, 18_000), me.pick(0, 3));
        let wait = me.pick(50, 3_000);
        // Several in a row now and then.
        if how > 0 {
            me.sleep(us);
        }
        let mut item = Item {
            from,
            number: (me.epoch - 1) * ITEMS_EACH + n,
            sent: 0,
        };
        let mut again = faults::due(Fault::Item);
        loop {
            item.sent = now(me.cx);
            let sent = if how == 1 {
                me.timed(Doing::Send, wait, |d| ITEMS.send(me.cx, item, d).ok())
            } else {
                me.peer(Doing::Send, |d| ITEMS.send(me.cx, item, d).ok())
            };
            if sent.is_some() && !core::mem::take(&mut again) {
                break;
            }
        }
    }
}

fn receive(me: &mut Me) {
    let mut next = [(me.epoch - 1) * ITEMS_EACH; 2];
    for n in 0..2 * ITEMS_EACH {
        let (how, wait, busy) = (me.pick(0, 7), me.pick(50, 10_000), me.pick(0, 10_000));
        // For a while it is slower than the senders, so the queue is full and each item that it
        // takes has to wake one of them.
        if how == 0 || n / 100 == 1 {
            me.sleep(busy);
        }
        let item = loop {
            let start = now(me.cx);
            let item = if how < 4 {
                me.timed(Doing::Receive, wait, |d| ITEMS.receive(me.cx, d).ok())
            } else {
                me.peer(Doing::Receive, |d| ITEMS.receive(me.cx, d).ok())
            };
            if let Some(item) = item {
                // It already waited when the item came, so it had to wake at once.
                let age = now(me.cx).wrapping_sub(item.sent);
                if item.sent.wrapping_sub(start) as i32 > 0 && age > me.task.limit {
                    fail(Kind::Late, me.task.name, "an item was left", age, item.sent);
                }
                break item;
            }
        };
        if item.number != next[item.from] {
            let (a, b) = (item.number, next[item.from]);
            fail(Kind::Order, "queue", item.from, a, b);
        }
        next[item.from] += 1;
    }
}

// Event flags: one thread sets the bits of a round, three wait for them in different ways.

static FLAGS: EventFlags = EventFlags::new();
static ANSWERS: Semaphore = Semaphore::new(0);
const ROUNDS: u32 = 100;
/// Two rounds in a row use different bits, so nobody can see those of the round before.
fn bits_of(round: u32) -> u32 {
    0x000F_0F01 << (round % 2 * 4)
}

fn set_flags(me: &mut Me) {
    for round in 0..ROUNDS {
        let (us, at_once) = (me.pick(50, 30_000), me.pick(0, 1) == 0);
        me.sleep(us);
        let bits = bits_of(round);
        if at_once {
            FLAGS.set(me.cx, bits);
        } else {
            for shift in 0..32 {
                if bits & 1 << shift != 0 {
                    FLAGS.set(me.cx, 1 << shift);
                }
            }
        }
        for _ in 0..3 {
            me.peer(Doing::Flags, |d| ANSWERS.acquire(me.cx, d))
                .unwrap();
        }
        FLAGS.clear(bits);
    }
}

fn wait_flags(me: &mut Me, number: u32) {
    for round in 0..ROUNDS {
        let bits = bits_of(round) & [0xFF, 0xFF00, !0][number as usize];
        let any = me.pick(0, 1) == 0;
        let wait = if any {
            Wait::Any(bits)
        } else {
            Wait::All(bits)
        };
        let got = me
            .peer(Doing::Flags, |d| FLAGS.wait(me.cx, wait, d))
            .unwrap();
        if got & !bits != 0 || got == 0 || !any && got != bits {
            fail(Kind::Data, me.task.name, wait, got, bits);
        }
        ANSWERS.release(me.cx);
    }
}

// Notifications, there and back.

static ASKED_AT: AtomicU32 = AtomicU32::new(0);

fn notify(me: &mut Me) {
    for round in 0..200 {
        let us = me.pick(50, 15_000);
        me.sleep(us);
        ASKED_AT.store(now(me.cx), Relaxed);
        id_of(ANSWERER).notify(me.cx, 1 << (round % 32));
        let bits = me
            .peer(Doing::Notification, |d| me.cx.wait_notification(d))
            .unwrap();
        if bits != !(1 << (round % 32)) {
            fail(Kind::Data, me.task.name, round, bits, 0);
        }
    }
}

fn answer(me: &mut Me) {
    for round in 0..200 {
        let bits = me
            .peer(Doing::Notification, |d| me.cx.wait_notification(d))
            .unwrap();
        let late = now(me.cx).wrapping_sub(ASKED_AT.load(Relaxed));
        raise_to(&me.task.worst, late);
        if late > me.task.limit {
            let limit = me.task.limit;
            fail(Kind::Late, me.task.name, Doing::Notification, late, limit);
        }
        if bits != 1 << (round % 32) {
            fail(Kind::Data, me.task.name, round, bits, 0);
        }
        id_of(NOTIFIER).notify(me.cx, !bits);
    }
}

// Long work that takes turns with others of the same priority.

/// Work whose result depends on whole and floating-point registers.
#[inline(never)]
fn crunch(seed: u32, rounds: u32) -> u32 {
    let (mut whole, mut real) = (seed | 1, seed as f32);
    for _ in 0..rounds {
        whole = black_box(whole.wrapping_mul(0x9E37_79B1).rotate_left(7));
        real = black_box(real * 0.75 + (whole >> 16) as f32);
    }
    whole ^ real.to_bits()
}

fn compute(me: &mut Me) {
    for _ in 0..45 {
        let (us, rounds) = (me.pick(5_000, 60_000), me.pick(1_000, 35_000));
        let seed = me.pick(0, 1 << 20);
        me.sleep(us);
        let first = crunch(seed, rounds);
        me.cx.give_way();
        let second = crunch(seed, rounds);
        if first != second {
            fail(Kind::Data, me.task.name, "a result changed", first, second);
        }
    }
}

// Interrupts at random times, on all three levels, each with a thread that waits for it.

const RAISES: u32 = 700;
static RAISES_LEFT: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
pub static RAISED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// Raised again before the handler ran, which gives one interrupt.
pub static MERGED: AtomicU32 = AtomicU32::new(0);
static HANDLED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// The same, but counted after the handler has called the kernel, and only if it had room.
static SIGNALLED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static HANDLED_AT: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static SERVED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static NO_ROOM: AtomicU32 = AtomicU32::new(0);
static SEEN: Semaphore = Semaphore::new(0);
static STAMPS: Queue<u32, 4> = Queue::new();
static SIGNALS: EventFlags = EventFlags::new();

/// Raises the interrupt of level `index` + 1. Called by the second timer's interrupt.
pub fn raise(index: usize) {
    let Some(left) = RAISES_LEFT.get(index) else {
        return;
    };
    if left.load(Relaxed) == 0 {
        return;
    }
    left.fetch_sub(1, Relaxed);
    let source = Source::SOFTWARE[index + 1];
    if source.is_raised() {
        MERGED.fetch_add(1, Relaxed);
    } else {
        RAISED[index].fetch_add(1, Relaxed);
        source.raise();
    }
}

pub fn connect_handlers() {
    fn handler<const INDEX: usize>() {
        Source::SOFTWARE[INDEX + 1].clear();
        let now = timer::now() as u32;
        HANDLED_AT[INDEX].store(now, Relaxed);
        HANDLED[INDEX].fetch_add(1, Relaxed);
        // SAFETY: this is the handler of an interrupt of level 1 to 3.
        let room = unsafe {
            in_interrupt(|isr| match INDEX {
                0 => {
                    if !faults::due(Fault::LostPermit) {
                        SEEN.release_from_isr(isr);
                    }
                    true
                }
                1 => faults::due(Fault::LostItem) || STAMPS.try_send(isr, now).is_ok(),
                _ => {
                    let (task, id) = (&TASKS[HANDLER_3], id_of(HANDLER_3));
                    let lose =
                        |doing, fault| task.does(doing) && id.is_blocked() && faults::due(fault);
                    if !lose(Doing::Notification, Fault::LostNotification) {
                        id.notify_from_isr(isr, 1);
                    }
                    if !lose(Doing::Flags, Fault::LostFlags) {
                        SIGNALS.set_from_isr(isr, 1);
                    }
                    true
                }
            })
        };
        let count = if room { &SIGNALLED[INDEX] } else { &NO_ROOM };
        count.fetch_add(1, Relaxed);
    }
    interrupt::connect(Source::SOFTWARE[1], Level::One, handler::<0>);
    interrupt::connect(Source::SOFTWARE[2], Level::Two, handler::<1>);
    interrupt::connect(Source::SOFTWARE[3], Level::Three, handler::<2>);
}

/// Whether the thread of this handler has served all interrupts of the epoch.
fn all_served(index: usize) -> bool {
    RAISES_LEFT[index].load(Relaxed) == 0
        && RAISED[index].load(Relaxed) == HANDLED[index].load(Relaxed)
        && HANDLED[index].load(Relaxed)
            == SERVED[index].load(Relaxed) + if index == 1 { NO_ROOM.load(Relaxed) } else { 0 }
}

fn check_handler(me: &Me, stamp: u32) {
    let late = now(me.cx).wrapping_sub(stamp);
    raise_to(&me.task.worst, late);
    if late > me.task.limit {
        let limit = me.task.limit;
        fail(Kind::Late, me.task.name, "after its interrupt", late, limit);
    }
}

const PAUSE: u32 = 20_000;

fn after_handler_1(me: &mut Me) {
    while !all_served(0) {
        let got = me.timed(Doing::Permit, PAUSE, |d| SEEN.acquire(me.cx, d).ok());
        // Without a permit there must be nothing to serve, or only since a moment.
        if got.is_some() || HANDLED[0].load(Relaxed) != SERVED[0].load(Relaxed) {
            check_handler(me, HANDLED_AT[0].load(Relaxed));
        }
        SERVED[0].fetch_add(got.is_some().into(), Relaxed);
    }
}

fn after_handler_2(me: &mut Me) {
    while !all_served(1) {
        let wait = |d| STAMPS.receive(me.cx, d).ok();
        if let Some(stamp) = me.timed(Doing::Receive, PAUSE, wait) {
            check_handler(me, stamp);
            SERVED[1].fetch_add(1, Relaxed);
        }
    }
}

fn after_handler_3(me: &mut Me) {
    let mut turn = 0;
    while !all_served(2) {
        turn += 1;
        if turn % 2 == 0 {
            let wait = |d| me.cx.wait_notification(d).ok();
            me.timed(Doing::Notification, PAUSE, wait);
        } else {
            let wait = |d| SIGNALS.wait(me.cx, Wait::Any(1), d).ok();
            me.timed(Doing::Flags, PAUSE, wait);
        }
        // Each interrupt gives both. What is left of the other one would end the next wait at once.
        let _ = me.cx.wait_notification(Deadline::NOW);
        SIGNALS.clear(1);
        // Several interrupts may give one signal.
        let handled = HANDLED[2].load(Relaxed);
        if handled != SERVED[2].swap(handled, Relaxed) {
            check_handler(me, HANDLED_AT[2].load(Relaxed));
        }
    }
}

// Flash windows. Only reads, because 24 hours of erasing would wear a sector out.

fn read_flash(me: &mut Me) {
    static SUM: AtomicU32 = AtomicU32::new(0);
    // SAFETY: only this thread uses flash commands, and the windows mask the interrupts.
    let mut flash = WindowedFlash::new(me.cx, unsafe { RomFlash::new() });
    for _ in 0..20 {
        let us = me.pick(1_000, 150_000);
        me.sleep(us);
        let mut bytes = [0; 256];
        flash.read(LAYOUT.slots[0], &mut bytes).unwrap();
        let sum = bytes.iter().fold(1u32, |sum, &byte| {
            sum.wrapping_mul(31).wrapping_add(byte.into())
        });
        let before = SUM.swap(sum, Relaxed);
        if before != 0 && before != sum {
            fail(Kind::Data, me.task.name, "flash reads differ", before, sum);
        }
    }
}

// Threads that end, and others that start in their place.

const CHILDREN: usize = 3;
const CHILD_STACK: usize = 2048;
static CHILD_STACKS: [Stack<CHILD_STACK>; CHILDREN] = [const { Stack::new() }; CHILDREN];
static CHILD_SLEEP: [AtomicU32; CHILDREN] = [const { AtomicU32::new(0) }; CHILDREN];
static CHILD_SUM: AtomicU32 = AtomicU32::new(0);
static ENDED: Semaphore = Semaphore::new(0);
pub static STARTS: AtomicU32 = AtomicU32::new(0);
pub static CHILD_FREE: AtomicU32 = AtomicU32::new(u32::MAX);

fn bottom(number: usize) -> *mut u8 {
    (&raw const CHILD_STACKS[number]).cast_mut().cast()
}

extern "C" fn child(number: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    if faults::due(Fault::Stack) {
        // SAFETY: inside this thread's own stack, far below what it uses. The kernel's guard is
        // there, and must notice.
        unsafe { bottom(number).write_volatile(0) };
    }
    let us = CHILD_SLEEP[number].load(Relaxed);
    let until = cx.now() + micros(us);
    cx.sleep_until(until);
    if cx.now() < until {
        fail(Kind::Early, "child", Doing::Sleep, us, 0);
    }
    if let Some(me) = current_index().and_then(info) {
        CHILD_FREE.fetch_min((me.stack_size - me.stack_used) as u32, Relaxed);
    }
    CHILD_SUM.fetch_add(us, Relaxed);
    ENDED.release(&cx);
    cx.exit()
}

fn restart(me: &mut Me) {
    for _ in 0..60 {
        let mut ids = [None; CHILDREN];
        let mut sum = 0;
        CHILD_SUM.store(0, Relaxed);
        for (number, id) in ids.iter_mut().enumerate() {
            // More urgent than this thread, so a child is gone once it has said that it ends.
            let priority = Priority::new(me.pick(5, 13) as u8);
            let us = me.pick(1, 25_000);
            CHILD_SLEEP[number].store(us, Relaxed);
            sum += us;
            let (stack, size) = (bottom(number), CHILD_STACK);
            // SAFETY: the last thread on this stack has ended, as the wait below makes sure.
            *id = unsafe { spawn_raw("child", priority, stack, size, child, number) }.ok();
            STARTS.fetch_add(1, Relaxed);
        }
        for _ in ids {
            me.peer(Doing::Epoch, |d| ENDED.acquire(me.cx, d)).unwrap();
        }
        let got = CHILD_SUM.load(Relaxed);
        if got != sum {
            fail(Kind::Count, "children", me.epoch, got, sum);
        }
        for id in ids {
            let Some(id) = id else {
                fail(Kind::Count, "no room for a child", me.epoch, 0, 0)
            };
            // Its number may be in use again soon, but this name must stay dead.
            id.notify(me.cx, 1);
            if id.priority().is_some() {
                fail(Kind::Data, "child", "still there after its end", 0, 0);
            }
        }
    }
}
