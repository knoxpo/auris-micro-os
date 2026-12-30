//! Whether nobody else wants to run. A thread asks this before it sends the chip to sleep.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

static ANSWER: Semaphore = Semaphore::new(0);

#[test]
fn a_thread_is_alone_while_all_others_wait() {
    sim::boot(|cx| {
        assert!(is_alone(), "only the idle thread");
        sim::spawn("waits", 9, |cx| {
            ANSWER.acquire(cx, Deadline::NEVER).unwrap();
        });
        assert!(is_alone(), "it waits");
        // It does not run before the interrupts are allowed again.
        sim::masked(|| {
            ANSWER.release(cx);
            assert!(!is_alone(), "a more urgent one");
        });
        assert!(is_alone(), "it has ended");
        sim::spawn("same", 1, |_| ());
        assert!(!is_alone(), "one with the same priority has its turn later");
        cx.sleep(Duration::from_millis(1));
        assert!(is_alone());
    });
}
