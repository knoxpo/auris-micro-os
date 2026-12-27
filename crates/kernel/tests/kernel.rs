//! The kernel's behaviour, on a simulated chip.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use std::sync::Mutex as Log;

use auris_kernel::*;
use sim::{busy, interrupt, spawn};

static LOG: Log<Vec<String>> = Log::new(Vec::new());

fn log(text: impl Into<String>) {
    LOG.lock().unwrap().push(text.into());
}
fn take() -> String {
    std::mem::take(&mut *LOG.lock().unwrap()).join(" ")
}
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn after(cx: &ThreadCx, n: u64) -> Deadline {
    Deadline::at(cx.now() + ms(n))
}

type Scenario = fn(&ThreadCx);

#[test]
fn kernel() {
    sim::boot(|cx| {
        let scenarios: [(&str, Scenario); 27] = [
            ("names_for_crash_records", names_for_crash_records),
            ("priorities", priorities),
            ("sleep", sleep),
            ("turns", turns),
            (
                "leaving_the_middle_of_a_queue",
                leaving_the_middle_of_a_queue,
            ),
            ("turns_survive_preemption", turns_survive_preemption),
            ("semaphore", semaphore),
            ("interrupts", interrupts),
            ("inheritance", inheritance),
            ("inheritance_chain", inheritance_chain),
            ("waiters_follow_the_mutex", waiters_follow_the_mutex),
            ("inheritance_ends_on_timeout", inheritance_ends_on_timeout),
            ("recursive", recursive),
            ("queue", queue),
            ("flags", flags),
            ("cleared_flags_still_count", cleared_flags_still_count),
            ("giving_way_ends_the_turn", giving_way_ends_the_turn),
            ("giving_way_alone", giving_way_alone),
            (
                "giving_way_to_a_more_urgent_thread",
                giving_way_to_a_more_urgent_thread,
            ),
            ("early_alarms", early_alarms),
            ("every_priority", every_priority),
            ("stack_guard", stack_guard),
            ("masked_threads_switch_later", masked_threads_switch_later),
            ("notifications", notifications),
            ("notifications_from_anywhere", notifications_from_anywhere),
            ("slots_are_reused", slots_are_reused),
            ("flash_windows", flash_windows),
        ];
        for (name, scenario) in scenarios {
            println!("{name}");
            scenario(cx);
            assert_eq!(take(), "", "{name} left something in the log");
            assert!(info(2).is_none(), "{name} left a thread behind");
        }
    });
}

/// Keeps the test thread ahead of the threads it starts, until it sleeps.
struct Together<'a>(&'a ThreadCx);
fn together(cx: &ThreadCx) -> Together<'_> {
    cx.id().set_priority(cx, Priority::MAX);
    Together(cx)
}
impl Drop for Together<'_> {
    fn drop(&mut self) {
        self.0.id().set_priority(self.0, Priority::new(1));
    }
}

/// The port gets each name before the thread runs, also in a place that was used before.
fn names_for_crash_records(cx: &ThreadCx) {
    fn note(_: &ThreadCx) {
        let name = sim::NAMES.lock().unwrap()[current_index().unwrap()];
        log(str::from_utf8(&name).unwrap().trim_end_matches('\0'));
    }
    for name in ["first", "second", "a name that is too long"] {
        spawn(name, 5, note);
        cx.give_way();
    }
    assert_eq!(take(), "first second a name that is t");
}

fn priorities(cx: &ThreadCx) {
    static GO: Semaphore = Semaphore::new(0);
    for (name, priority) in [("low", 5), ("high", 9), ("middle", 7)] {
        spawn(name, priority, move |cx| {
            GO.acquire(cx, Deadline::NEVER).unwrap();
            log(name);
        });
    }
    cx.sleep(ms(1));
    // The highest waiter gets the first permit and runs before `release` returns.
    for _ in 0..3 {
        GO.release(cx);
        log("released");
    }
    assert_eq!(take(), "high released middle released low released");
}

fn sleep(cx: &ThreadCx) {
    let start = cx.now();
    for n in [30, 10, 20] {
        spawn("sleeper", 5, move |cx| {
            cx.sleep(ms(n));
            log(format!("{}", (cx.now() - start).as_micros()));
        });
    }
    cx.sleep(ms(40));
    assert_eq!((cx.now() - start), ms(40));
    assert_eq!(take(), "10000 20000 30000");
    // A time that has passed does not block.
    cx.sleep_until(start);
    assert_eq!((cx.now() - start), ms(40));
}

fn turns(cx: &ThreadCx) {
    let _all = together(cx);
    let start = cx.now();
    for name in ["a", "b"] {
        spawn(name, 5, move |cx| {
            for _ in 0..3 {
                busy(10_000);
                log(format!("{name}{}", (cx.now() - start).as_micros() / 1000));
            }
        });
    }
    cx.sleep(ms(100));
    let log = take();
    let order: String = log.split(' ').map(|s| &s[..1]).collect();
    assert_eq!(order.matches('a').count(), 3, "{log}");
    assert!(
        !order.contains("aaa") && !order.contains("bbb"),
        "they take turns: {log}"
    );
}

/// Taking a thread from the middle of a queue keeps the threads around it in order.
fn leaving_the_middle_of_a_queue(cx: &ThreadCx) {
    let _all = together(cx);
    let [_, b, _] = ["a", "b", "c"].map(|name| spawn(name, 5, move |_| log(name)));
    b.set_priority(cx, Priority::new(3));
    cx.sleep(ms(1));
    assert_eq!(take(), "a c b");
}

/// A busy thread that is interrupted more often than its turn is long must still give its
/// peer a chance.
fn turns_survive_preemption(cx: &ThreadCx) {
    let _all = together(cx);
    spawn("often", 9, |cx| {
        for _ in 0..30 {
            cx.sleep(ms(3));
            busy(100);
        }
    });
    let start = cx.now();
    for name in ["a", "b"] {
        spawn(name, 5, move |cx| {
            busy(30_000);
            log(format!("{}", (cx.now() - start).as_micros() / 1000));
        });
    }
    cx.sleep(ms(200));
    // One after the other, the first would finish at 31 ms.
    let log = take();
    let done: Vec<u64> = log.split(' ').map(|n| n.parse().unwrap()).collect();
    assert!(done.len() == 2 && done[0] >= 50 && done[1] <= 65, "{log}");

    static SHARED: Semaphore = Semaphore::new(0);
    spawn("often", 9, |cx| (0..30).for_each(|_| cx.sleep(ms(3))));
    spawn("greedy", 5, |_| busy(60_000));
    spawn("peer", 5, |cx| {
        SHARED.release(cx);
    });
    let start = cx.now();
    SHARED.acquire(cx, Deadline::NEVER).unwrap();
    assert!((cx.now() - start) <= ms(80));
    cx.sleep(ms(100));
}

fn semaphore(cx: &ThreadCx) {
    static S: Semaphore = Semaphore::with_max(1, 1);
    assert!(!S.release(cx), "already full");
    assert_eq!(S.acquire(cx, Deadline::NOW), Ok(()));
    assert_eq!(S.acquire(cx, Deadline::NOW), Err(TimedOut));
    let start = cx.now();
    assert_eq!(S.acquire(cx, after(cx, 5)), Err(TimedOut));
    assert_eq!(cx.now() - start, ms(5));
    // Equal priorities are served in order of arrival.
    for name in ["first", "second"] {
        spawn(name, 5, move |cx| {
            S.acquire(cx, Deadline::NEVER).unwrap();
            log(name);
        });
    }
    cx.sleep(ms(1));
    S.release(cx);
    S.release(cx);
    assert_eq!(take(), "first second");
    // A waiter that gave up does not swallow a permit.
    spawn("impatient", 5, |cx| {
        assert!(S.acquire(cx, after(cx, 1)).is_err())
    });
    cx.sleep(ms(2));
    S.release(cx);
    assert!(S.try_acquire());
}

fn interrupts(cx: &ThreadCx) {
    static S: Semaphore = Semaphore::new(0);
    static Q: Queue<u8, 1> = Queue::new();
    spawn("handler thread", 9, |cx| {
        S.acquire(cx, Deadline::NEVER).unwrap();
        log("thread");
    });
    cx.sleep(ms(1));
    interrupt(|isr| {
        S.release_from_isr(isr);
        log("isr");
        assert_eq!(Q.try_send(isr, 1), Ok(()));
        assert_eq!(Q.try_send(isr, 2), Err(Full(2)));
    });
    log("back");
    assert_eq!(take(), "isr thread back");
    assert_eq!(Q.receive(cx, Deadline::NOW), Ok(1));
}

/// The classic case: low holds a mutex that high wants, while middle is busy.
fn inheritance(cx: &ThreadCx) {
    let _all = together(cx);
    static M: Mutex<u32> = Mutex::new(0);
    let low = spawn("low", 2, |cx| {
        let mut value = M.lock(cx, Deadline::NEVER).unwrap();
        busy(5_000);
        *value += 1;
        drop(value);
        assert_eq!(cx.id().priority(), Some(Priority::new(2)));
        log("low");
    });
    spawn("middle", 5, |cx| {
        cx.sleep(ms(2));
        busy(50_000);
        log("middle");
    });
    spawn("high", 9, move |cx| {
        cx.sleep(ms(1));
        let start = cx.now();
        let value = M.lock(cx, Deadline::NEVER).unwrap();
        assert_eq!(*value, 1);
        assert_eq!(
            cx.now() - start,
            ms(4),
            "waited only for the rest of low's work"
        );
        log("high");
    });
    spawn("probe", 10, move |cx| {
        cx.sleep(ms(3));
        assert_eq!(low.priority(), Some(Priority::new(9)));
    });
    cx.sleep(ms(100));
    assert_eq!(take(), "high middle low");
}

/// c waits for b, which waits for a: a must inherit from c.
fn inheritance_chain(cx: &ThreadCx) {
    let _all = together(cx);
    static ONE: Mutex<()> = Mutex::new(());
    static TWO: Mutex<()> = Mutex::new(());
    let a = spawn("a", 2, |cx| {
        let _one = ONE.lock(cx, Deadline::NEVER).unwrap();
        busy(10_000);
    });
    let b = spawn("b", 4, |cx| {
        cx.sleep(ms(1));
        let _two = TWO.lock(cx, Deadline::NEVER).unwrap();
        let _one = ONE.lock(cx, Deadline::NEVER).unwrap();
        log("b");
    });
    spawn("c", 8, |cx| {
        cx.sleep(ms(2));
        let _two = TWO.lock(cx, Deadline::NEVER).unwrap();
        log("c");
    });
    spawn("probe", 10, move |cx| {
        cx.sleep(ms(3));
        assert_eq!(a.priority(), Some(Priority::new(8)));
        assert_eq!(b.priority(), Some(Priority::new(8)));
    });
    cx.sleep(ms(50));
    assert_eq!(take(), "b c");
}

/// Those that still wait for a mutex must lend their priority to its new holder.
fn waiters_follow_the_mutex(cx: &ThreadCx) {
    let _all = together(cx);
    static M: Mutex<()> = Mutex::new(());
    static N: Mutex<()> = Mutex::new(());
    spawn("low", 2, |cx| {
        let guard = M.lock(cx, Deadline::NEVER).unwrap();
        busy(10_000);
        drop(guard);
        assert_eq!(cx.id().priority(), Some(Priority::new(2)));
        log("low");
    });
    let a = spawn("a", 4, |cx| {
        cx.sleep(ms(1));
        let _n = N.lock(cx, Deadline::NEVER).unwrap();
        let _m = M.lock(cx, Deadline::NEVER).unwrap();
        log("a");
    });
    let b = spawn("b", 6, |cx| {
        cx.sleep(ms(2));
        let _m = M.lock(cx, Deadline::NEVER).unwrap();
        busy(10_000);
        log("b");
    });
    spawn("c", 8, |cx| {
        cx.sleep(ms(15));
        let _n = N.lock(cx, Deadline::NEVER).unwrap();
        log("c");
    });
    spawn("probe", 10, move |cx| {
        cx.sleep(ms(14));
        assert_eq!(b.priority(), Some(Priority::new(6)));
        cx.sleep(ms(2));
        assert_eq!(a.priority(), Some(Priority::new(8)));
        assert_eq!(b.priority(), Some(Priority::new(8)));
    });
    cx.sleep(ms(50));
    assert_eq!(take(), "b a c low");
}

fn inheritance_ends_on_timeout(cx: &ThreadCx) {
    let _all = together(cx);
    static M: Mutex<()> = Mutex::new(());
    let low = spawn("low", 2, |cx| {
        let _guard = M.lock(cx, Deadline::NEVER).unwrap();
        busy(20_000);
    });
    spawn("high", 9, move |cx| {
        cx.sleep(ms(1));
        assert!(M.lock(cx, after(cx, 5)).is_err());
        assert_eq!(low.priority(), Some(Priority::new(2)));
        log("gave up");
    });
    cx.sleep(ms(50));
    assert!(M.lock(cx, Deadline::NOW).is_ok());
    assert_eq!(take(), "gave up");
}

fn recursive(cx: &ThreadCx) {
    static M: RecursiveMutex = RecursiveMutex::new();
    M.lock(cx, Deadline::NOW).unwrap();
    M.lock(cx, Deadline::NOW).unwrap();
    M.unlock(cx);
    spawn("other", 5, |cx| {
        assert_eq!(M.lock(cx, Deadline::NOW), Err(TimedOut));
        M.lock(cx, Deadline::NEVER).unwrap();
        log("other");
        M.unlock(cx);
    });
    cx.sleep(ms(1));
    log("unlock");
    M.unlock(cx);
    assert_eq!(take(), "unlock other");
}

fn queue(cx: &ThreadCx) {
    static Q: Queue<u32, 3> = Queue::new();
    spawn("sender", 5, |cx| {
        for n in 0..10 {
            Q.send(cx, n, Deadline::NEVER).unwrap();
        }
        log("sent");
    });
    cx.sleep(ms(1));
    assert_eq!(Q.len(), 3);
    assert_eq!(Q.send(cx, 99, after(cx, 2)), Err(Full(99)));
    for n in 0..10 {
        assert_eq!(Q.receive(cx, Deadline::NEVER), Ok(n));
    }
    assert_eq!(take(), "sent");
    assert!(Q.is_empty());
    assert_eq!(Q.receive(cx, after(cx, 2)), Err(TimedOut));
}

fn flags(cx: &ThreadCx) {
    static F: EventFlags = EventFlags::new();
    spawn("any", 5, |cx| {
        log(format!(
            "any{}",
            F.wait(cx, Wait::Any(6), Deadline::NEVER).unwrap()
        ))
    });
    spawn("all", 6, |cx| {
        log(format!(
            "all{}",
            F.wait(cx, Wait::All(6), Deadline::NEVER).unwrap()
        ))
    });
    cx.sleep(ms(1));
    F.set(cx, 1);
    F.set(cx, 2);
    log("then");
    interrupt(|isr| F.set_from_isr(isr, 4));
    assert_eq!(take(), "any2 then all6");
    F.clear(3);
    assert_eq!(F.get(), 4);
    assert_eq!(F.wait(cx, Wait::Any(3), after(cx, 1)), Err(TimedOut));
}

fn notifications_from_anywhere(cx: &ThreadCx) {
    let t = spawn("notified", 5, |cx| {
        for _ in 0..3 {
            log(cx.wait_notification(Deadline::NEVER).unwrap().to_string());
        }
    });
    t.notify_from_anywhere(1);
    log("thread");
    sim::masked(|| {
        t.notify_from_anywhere(2);
        log("masked");
    });
    interrupt(|_| {
        t.notify_from_anywhere(4);
        log("handler");
    });
    cx.sleep(ms(1));
    // Ended by now, so nothing happens.
    t.notify_from_anywhere(8);
    assert_eq!(take(), "1 thread masked 2 handler 4");
}

fn notifications(cx: &ThreadCx) {
    let t = spawn("notified", 5, |cx| {
        cx.sleep(ms(1));
        for _ in 0..2 {
            log(format!(
                "{}",
                cx.wait_notification(Deadline::NEVER).unwrap()
            ));
        }
        assert_eq!(cx.wait_notification(after(cx, 1)), Err(TimedOut));
    });
    t.notify(cx, 1);
    t.notify(cx, 4);
    cx.sleep(ms(2));
    interrupt(|isr| t.notify_from_isr(isr, 8));
    assert_eq!(take(), "5 8");
    cx.sleep(ms(5));
}

fn slots_are_reused(cx: &ThreadCx) {
    let old = spawn("old", 5, |_| {});
    cx.sleep(ms(1));
    let new = spawn("new", 5, |cx| cx.sleep(ms(5)));
    cx.sleep(ms(1));
    assert_eq!(old.priority(), None);
    assert_eq!(new.priority(), Some(Priority::new(5)));
    old.set_priority(cx, Priority::MAX);
    assert_eq!(new.priority(), Some(Priority::new(5)));
    cx.sleep(ms(10));
}

fn cleared_flags_still_count(cx: &ThreadCx) {
    static F: EventFlags = EventFlags::new();
    // The first waiter clears the flag before the others run. The last two are equally
    // urgent, so the one that waited longer goes first.
    for (name, priority) in [("first", 9), ("second", 5), ("third", 5)] {
        spawn(name, priority, move |cx| {
            assert_eq!(F.wait(cx, Wait::Any(3), after(cx, 50)), Ok(1));
            F.clear(1);
            log(name);
        });
    }
    spawn("other", 9, |cx| {
        assert_eq!(F.wait(cx, Wait::All(3), after(cx, 50)), Err(TimedOut));
        log("other");
    });
    cx.sleep(ms(1));
    F.set(cx, 1);
    assert_eq!(take(), "first second third");
    cx.sleep(ms(60));
    assert_eq!(take(), "other");
}

fn giving_way_ends_the_turn(cx: &ThreadCx) {
    let all = together(cx);
    let start = cx.now();
    let at = move |cx: &ThreadCx, name| {
        log(format!("{name}{}", (cx.now() - start).as_micros() / 1000));
    };
    spawn("a", 5, move |cx| {
        busy(9_000);
        cx.give_way();
        // A whole turn of 10 ms again, not the 1 ms that was left.
        at(cx, "a");
        busy(5_000);
        at(cx, "a");
    });
    spawn("b", 5, move |cx| {
        busy(1_000);
        cx.give_way();
        // Not charged for what `a` did before it gave way.
        busy(5_000);
        at(cx, "b");
    });
    cx.sleep(ms(50));
    drop(all);
    assert_eq!(take(), "a10 a15 b20");
}

/// If nobody else is ready, a new turn begins at once, and not when a peer comes.
fn giving_way_alone(cx: &ThreadCx) {
    let all = together(cx);
    let start = cx.now();
    let at = move |cx: &ThreadCx, name| {
        log(format!("{name}{}", (cx.now() - start).as_micros() / 1000));
    };
    // First, so that it sleeps when `a` starts.
    spawn("b", 5, move |cx| {
        cx.sleep(ms(8));
        at(cx, "b");
        busy(1_000);
    });
    spawn("a", 5, move |cx| {
        busy(4_000);
        cx.give_way();
        // The peer comes at 8 ms, and the turn ends at 14.
        busy(12_000);
        at(cx, "a");
    });
    cx.sleep(ms(50));
    drop(all);
    assert_eq!(take(), "b14 a17");
}

/// The time of the urgent thread must not be charged to the one that gave way.
fn giving_way_to_a_more_urgent_thread(cx: &ThreadCx) {
    static GO: Semaphore = Semaphore::new(0);
    let all = together(cx);
    let start = cx.now();
    let at = move |cx: &ThreadCx, name| {
        log(format!("{name}{}", (cx.now() - start).as_micros() / 1000));
    };
    spawn("urgent", 9, |cx| {
        GO.acquire(cx, Deadline::NEVER).unwrap();
        busy(20_000);
    });
    spawn("a", 5, move |cx| {
        busy(1_000);
        sim::masked(|| {
            cx.give_way();
            GO.release(cx);
        });
        at(cx, "a");
        busy(9_000);
        at(cx, "a");
    });
    spawn("b", 5, move |cx| {
        busy(9_000);
        at(cx, "b");
        busy(9_000);
        at(cx, "b");
    });
    cx.sleep(ms(80));
    drop(all);
    // 1 ms, 20 for the urgent one, and then turns of 10 ms.
    assert_eq!(take(), "b30 a31 a40 b48");
}

/// An alarm for something that is over finds nothing to do, and sets the next one.
fn early_alarms(cx: &ThreadCx) {
    static S: Semaphore = Semaphore::new(0);
    spawn("woken early", 5, |cx| {
        S.acquire(cx, after(cx, 5)).unwrap();
        cx.sleep(ms(20));
        log("late");
    });
    let start = cx.now();
    cx.sleep(ms(1));
    S.release(cx);
    // The alarm for 5 ms still comes, and wakes neither of them.
    cx.sleep(ms(10));
    assert_eq!(cx.now() - start, ms(11));
    assert_eq!(take(), "");
    cx.sleep(ms(10));
    assert_eq!(take(), "late");
}

/// The most urgent one goes first, whichever priorities are ready.
fn every_priority(cx: &ThreadCx) {
    let all = together(cx);
    let levels = (2..31).step_by(2).chain((3..31).step_by(2));
    for level in levels {
        spawn("one of many", level, move |_| log(format!("{level}")));
    }
    drop(all);
    let expected: Vec<String> = (2..31).rev().map(|level| level.to_string()).collect();
    assert_eq!(take(), expected.join(" "));
}

/// A change in any byte of the guard is noticed, and none above it matters.
fn stack_guard(cx: &ThreadCx) {
    extern "C" fn entry(stack: usize) -> ! {
        let noticed = |byte: usize| {
            let byte = (stack + byte) as *mut u8;
            // SAFETY: inside the stack of this thread, which the simulated chip does not use.
            unsafe { byte.write(!byte.read()) };
            let found = stack_check();
            // SAFETY: as above.
            unsafe { byte.write(!byte.read()) };
            found == Some("guarded")
        };
        assert!((0..32).all(noticed));
        assert!(!(32..1024).any(noticed));
        assert_eq!(stack_check(), None);
        log("checked");
        // SAFETY: the entry function of a thread.
        unsafe { ThreadCx::new() }.exit()
    }
    let stack = Box::leak(Box::new([0u128; 64])).as_mut_ptr().cast();
    // SAFETY: the stack is leaked, and its address is what `entry` expects.
    unsafe {
        spawn_raw(
            "guarded",
            Priority::new(5),
            stack,
            1024,
            entry,
            stack as usize,
        )
    }
    .unwrap();
    cx.sleep(ms(1));
    assert_eq!(take(), "checked");
}

fn masked_threads_switch_later(cx: &ThreadCx) {
    static S: Semaphore = Semaphore::new(0);
    spawn("urgent", 9, |cx| {
        S.acquire(cx, Deadline::NEVER).unwrap();
        log("urgent");
    });
    sim::masked(|| {
        S.release(cx);
        log("still masked");
    });
    assert_eq!(take(), "still masked urgent");
}

fn flash_windows(cx: &ThreadCx) {
    let _all = together(cx);
    on_flash_window(
        cx,
        Some(|window| match window {
            FlashWindow::Opens => log("opens"),
            FlashWindow::Closed(time) => log(format!("closed:{}", time.as_micros())),
        }),
    );
    spawn("urgent", 9, |cx| {
        cx.sleep(ms(1));
        log("urgent");
    });
    // Everything waits until the window is over, however urgent.
    cx.sleep(Duration::from_micros(500));
    assert_eq!(flash_window(cx, || sim::flash_operation(45_000)), ());
    cx.sleep(Duration::from_micros(1));
    assert_eq!(flash_window(cx, || 7), 7);
    assert_eq!(longest_flash_window(cx), ms(45));
    on_flash_window(cx, None);
    flash_window(cx, || sim::flash_operation(1));
    assert_eq!(take(), "opens closed:45000 urgent opens closed:0");
}
