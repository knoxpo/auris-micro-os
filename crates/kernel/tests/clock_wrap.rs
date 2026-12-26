//! Waits that reach across the moment when the lower half of the clock starts again at zero,
//! 71 minutes after a reset.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

const WRAP: u64 = 1 << 32;

#[test]
fn clock_wrap() {
    sim::start_clock_at(WRAP - 25_000);
    sim::boot(|cx| {
        static NEVER_RELEASED: Semaphore = Semaphore::new(0);
        static WOKEN: Queue<u64, 8> = Queue::new();
        // Deadlines before, at and after the wrap.
        for ms in [10, 25, 40] {
            sim::spawn("sleeper", 5, move |cx| {
                cx.sleep(Duration::from_millis(ms));
                let now = cx.now().as_micros();
                WOKEN.send(cx, now, Deadline::NOW).unwrap();
            });
        }
        let start = cx.now();
        let deadline = Deadline::at(start + Duration::from_millis(50));
        assert!(NEVER_RELEASED.acquire(cx, deadline).is_err());
        assert_eq!(cx.now() - start, Duration::from_millis(50));
        for expected in [WRAP - 15_000, WRAP, WRAP + 15_000] {
            assert_eq!(WOKEN.receive(cx, Deadline::NOW), Ok(expected));
        }
    });
}
