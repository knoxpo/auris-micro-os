//! The processor time of each thread, with the pretended clock, which only `busy` moves.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

fn index(name: &str) -> usize {
    let found = (0..MAX_THREADS).find(|&i| info(i).is_some_and(|t| t.name == name));
    found.expect("there is such a thread")
}

#[test]
fn each_thread_has_its_own_time() {
    sim::boot(|cx| {
        cx.id().set_priority(cx, Priority::new(31));
        sim::spawn("short", 2, |cx| {
            sim::busy(3_000);
            cx.sleep(Duration::from_millis(100));
        });
        sim::spawn("long", 3, |cx| {
            sim::busy(7_000);
            cx.sleep(Duration::from_millis(100));
        });
        let (short, long, test) = (index("short"), index("long"), index("test"));
        cx.sleep(Duration::from_millis(50));
        assert_eq!(processor_time(long), 7_000);
        assert_eq!(processor_time(short), 3_000);
        // The one that asks has its time up to now.
        let before = processor_time(test);
        sim::busy(500);
        assert_eq!(processor_time(test), before + 500);
        // Once they have ended, their slots are free, and a new thread there starts from nothing.
        cx.sleep(Duration::from_millis(100));
        assert_eq!(processor_time(long), 0);
        assert_eq!(processor_time(MAX_THREADS), 0);
        sim::spawn("next", 2, |cx| {
            sim::busy(100);
            cx.sleep(Duration::from_millis(100));
        });
        let next = index("next");
        assert!(next == short || next == long);
        assert_eq!(processor_time(next), 0);
        cx.sleep(Duration::from_millis(10));
        assert_eq!(processor_time(next), 100);
        // A sleep of the chip that a thread asks for is not its time, neither now nor after the next switch.
        let before = processor_time(test);
        sim::busy(60_000);
        slept(60_000);
        assert_eq!(processor_time(test), before);
        sim::busy(200);
        cx.sleep(Duration::from_millis(10));
        assert_eq!(processor_time(test), before + 200);
    });
}
