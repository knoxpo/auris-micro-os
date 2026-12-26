//! Shows priority inheritance in a trace.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::{trace::Event, *};

#[test]
fn trace() {
    sim::boot(|cx| {
        static M: Mutex<()> = Mutex::new(());
        // Stays ahead of the others until it sleeps.
        cx.id().set_priority(cx, Priority::new(31));
        trace::start();
        sim::spawn("low", 2, |cx| {
            let _guard = M.lock(cx, Deadline::NEVER).unwrap();
            sim::busy(5_000);
        });
        sim::spawn("high", 9, |cx| {
            cx.sleep(Duration::from_millis(1));
            drop(M.lock(cx, Deadline::NEVER).unwrap());
        });
        let named = |name| {
            let index = (0..MAX_THREADS).find(|&i| info(i).is_some_and(|t| t.name == name));
            index.unwrap() as u8
        };
        let (low, high) = (named("low"), named("high"));
        cx.sleep(Duration::from_millis(50));
        trace::stop();
        let seen: Vec<_> = trace::entries()
            .filter(|e| e.thread == low || e.thread == high)
            .map(|e| (e.at, e.thread, e.event))
            .collect();
        let wanted = [
            (1_000, high, Event::Wake),
            (1_000, high, Event::Run),
            (1_000, high, Event::Block),
            (1_000, low, Event::Priority(9)),
            (1_000, low, Event::Run),
            (5_000, high, Event::Wake),
            (5_000, low, Event::Priority(2)),
            (5_000, high, Event::Run),
        ];
        let at = seen.windows(wanted.len()).position(|w| w == wanted);
        assert!(at.is_some(), "{seen:#?}");
    });
}
