use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris_kernel::{Duration, Instant};
use auris_supervisor::{CheckIn, Step, Supervisor, Watch};

fn at(ms: u64) -> Instant {
    Instant::from_micros(ms * 1000)
}
fn wait(ms: u64) -> Step {
    Step::Wait(Duration::from_millis(ms))
}
fn confirm(ms: u64) -> Step {
    Step::Confirm(Duration::from_millis(ms))
}
const fn limit(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// Goes from step to step as a port does, until something else than waiting. Before each step,
/// `threads` do their work.
fn run(watch: &mut Watch, from: u64, until: u64, mut threads: impl FnMut(u64)) -> (u64, Step) {
    let mut now = from;
    loop {
        threads(now);
        match watch.step(at(now)) {
            Step::Wait(time) if now < until => {
                assert!(time >= limit(1) && time <= limit(1000));
                now += time.as_micros() / 1000;
            }
            step => {
                if matches!(step, Step::Confirm(_)) {
                    watch.confirmed();
                }
                return (now, step);
            }
        }
    }
}

#[test]
fn a_late_thread_is_noticed_at_its_limit() {
    static FAST: CheckIn = CheckIn::new("fast", limit(50));
    static SLOW: CheckIn = CheckIn::new("slow", limit(2500));
    static BOTH: Supervisor = Supervisor::new(&[&FAST, &SLOW]);
    // The clock of 32 bits starts again from 0 in the middle of this.
    let begin = (1 << 32) - 4000;
    let mut watch = Watch::new(&BOTH, false, at(begin));
    assert_eq!(watch.step(at(begin)), wait(50));
    let end = begin + 100_000;
    let good = run(&mut watch, begin, end, |now| {
        FAST.check_in_at(at(now));
        SLOW.check_in_at(at(now));
    });
    assert!(matches!(good, (now, Step::Wait(_)) if now >= end));
    let last = good.0;
    let late = run(&mut watch, last, u64::MAX, |now| FAST.check_in_at(at(now)));
    let expected = Step::Late {
        thread: "slow",
        limit: limit(2500),
    };
    assert_eq!(late, (last + 2500, expected));
}

#[test]
fn a_thread_that_never_checks_in_is_late_too() {
    static SILENT: CheckIn = CheckIn::new("silent", limit(300));
    static ONE: Supervisor = Supervisor::new(&[&SILENT]);
    // Not late at the start, however late that is.
    let mut watch = Watch::new(&ONE, false, at(77_777));
    let (when, step) = run(&mut watch, 77_777, u64::MAX, |_| ());
    assert_eq!(when, 77_777 + 300);
    assert!(matches!(
        step,
        Step::Late {
            thread: "silent",
            ..
        }
    ));
}

#[test]
fn a_check_in_after_the_clock_was_read_is_in_time() {
    static T: CheckIn = CheckIn::new("t", limit(100));
    static ONE: Supervisor = Supervisor::new(&[&T]);
    let mut watch = Watch::new(&ONE, false, at(1000));
    T.check_in_at(at(1003));
    assert_eq!(watch.step(at(1000)), wait(103));
}

#[test]
fn without_threads_it_only_feeds() {
    static NONE: Supervisor = Supervisor::new(&[]);
    let mut watch = Watch::new(&NONE, false, at(0));
    assert_eq!(watch.step(at(0)), wait(1000));
}

#[test]
fn a_new_version_is_confirmed_once_after_its_self_test() {
    static T: CheckIn = CheckIn::new("t", limit(100));
    static WORKS: AtomicBool = AtomicBool::new(false);
    static ONE: Supervisor =
        Supervisor::new(&[&T]).self_test(&[("sensor", || true), ("motor", || WORKS.load(Relaxed))]);
    let mut watch = Watch::new(&ONE, true, at(0));
    let (when, step) = run(&mut watch, 0, u64::MAX, |now| {
        T.check_in_at(at(now));
        WORKS.store(now >= 42_000, Relaxed);
    });
    assert_eq!((when, step), (42_000, confirm(100)));
    WORKS.store(false, Relaxed);
    let after = run(&mut watch, when, 200_000, |now| T.check_in_at(at(now)));
    assert!(matches!(after, (200_000.., Step::Wait(_))));
}

#[test]
fn a_good_version_still_runs_for_five_seconds_first() {
    static NONE: Supervisor = Supervisor::new(&[]);
    let mut watch = Watch::new(&NONE, true, at(500));
    assert_eq!(run(&mut watch, 500, u64::MAX, |_| ()), (5500, confirm(100)));
}

#[test]
fn a_failed_self_test_ends_after_a_minute() {
    static NONE: Supervisor =
        Supervisor::new(&[]).self_test(&[("sensor", || true), ("motor", || false)]);
    let mut watch = Watch::new(&NONE, true, at(0));
    assert_eq!(
        run(&mut watch, 0, u64::MAX, |_| ()),
        (60_000, Step::Failed("motor"))
    );
}

/// A thread with a long limit is not late yet, but it has not shown anything either.
#[test]
fn a_silent_thread_holds_the_confirmation_back() {
    static LONG: CheckIn = CheckIn::new("long", limit(3_600_000));
    static ONE: Supervisor = Supervisor::new(&[&LONG]);
    let mut watch = Watch::new(&ONE, true, at(0));
    let once = |now| {
        if now == 30_000 {
            LONG.check_in_at(at(now));
        }
    };
    assert_eq!(run(&mut watch, 0, u64::MAX, once), (30_000, confirm(100)));
    let mut watch = Watch::new(&ONE, true, at(0));
    assert_eq!(
        run(&mut watch, 0, u64::MAX, |_| ()),
        (60_000, Step::Failed("long"))
    );
}

#[test]
fn without_a_trial_no_check_is_asked() {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    static ONE: Supervisor = Supervisor::new(&[]).self_test(&[("never", || {
        ASKED.fetch_add(1, Relaxed);
        false
    })]);
    let mut watch = Watch::new(&ONE, false, at(0));
    let (_, step) = run(&mut watch, 0, 200_000, |_| ());
    assert_eq!((step, ASKED.load(Relaxed)), (wait(1000), 0));
}

#[test]
fn a_self_test_is_asked_every_100_ms() {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    static ONE: Supervisor = Supervisor::new(&[]).self_test(&[("counter", || {
        ASKED.fetch_add(1, Relaxed);
        false
    })]);
    let mut watch = Watch::new(&ONE, true, at(0));
    assert_eq!(watch.step(at(0)), wait(100));
    for now in (5000..6000).step_by(100) {
        assert_eq!(watch.step(at(now)), wait(100));
    }
    assert_eq!(ASKED.load(Relaxed), 10);
}

#[test]
fn a_confirmation_that_fails_is_tried_again_until_the_minute_is_over() {
    static NONE: Supervisor = Supervisor::new(&[]);
    let mut watch = Watch::new(&NONE, true, at(0));
    for now in (5000..60_000).step_by(100) {
        assert_eq!(watch.step(at(now)), confirm(100));
    }
    let mut late = Watch::new(&NONE, true, at(0));
    assert_eq!(watch.step(at(60_000)), Step::Failed("confirmation"));
    // Whoever is ready only at the end still gets one try.
    assert_eq!(late.step(at(60_000)), confirm(100));
    assert_eq!(late.step(at(60_100)), Step::Failed("confirmation"));
}

#[test]
fn a_late_thread_counts_while_the_confirmation_fails() {
    static T: CheckIn = CheckIn::new("t", limit(5050));
    static ONE: Supervisor = Supervisor::new(&[&T]);
    let mut watch = Watch::new(&ONE, true, at(0));
    T.check_in_at(at(0));
    assert_eq!(watch.step(at(5000)), confirm(50));
    assert!(matches!(watch.step(at(5050)), Step::Late { .. }));
}

#[test]
fn after_a_long_sleep_every_thread_has_its_whole_limit_again() {
    static HEART: CheckIn = CheckIn::new("heart", limit(400));
    static ONE: Supervisor = Supervisor::new(&[&HEART]);
    let mut watch = Watch::new(&ONE, false, at(0));
    HEART.check_in_at(at(100));
    assert_eq!(watch.step(at(300)), wait(200));
    // Hours without a check-in, because nobody could run.
    watch.slept(at(10_000_000));
    assert_eq!(watch.step(at(10_000_000)), wait(400));
    assert_eq!(watch.step(at(10_000_399)), wait(1));
    // It hangs after the sleep, and that counts.
    let step = watch.step(at(10_000_400));
    assert!(matches!(step, Step::Late { .. }), "{step:?}");
}
