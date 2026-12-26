//! The number that orders waiters and the generation of a thread start again at zero after a long
//! time. The feature `near-wraps` starts both just before that.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

static WOKEN: Queue<u64, 8> = Queue::new();
const WAITERS: u64 = 8;

fn after(cx: &ThreadCx, ms: u64) -> Deadline {
    Deadline::at(cx.now() + Duration::from_millis(ms))
}

/// Waiters go in the order in which they came, also if the number wraps between them. Half of
/// them wait for a semaphore and half for flags, because these compare it in different places.
fn first_come_first_served(cx: &ThreadCx) {
    static PERMITS: Semaphore = Semaphore::new(0);
    static FLAGS: EventFlags = EventFlags::new();
    // The first threads wait last, so their places cannot give the order away.
    for turn in (0..WAITERS).rev() {
        sim::spawn("waiter", 5, move |cx| {
            cx.sleep(Duration::from_millis(1 + turn));
            if turn % 2 == 0 {
                PERMITS.acquire(cx, Deadline::NEVER).unwrap();
            } else {
                FLAGS.wait(cx, Wait::Any(1), Deadline::NEVER).unwrap();
            }
            WOKEN.send(cx, turn, Deadline::NOW).unwrap();
        });
    }
    cx.sleep(Duration::from_millis(20));
    for _ in 0..WAITERS / 2 {
        PERMITS.release(cx);
    }
    FLAGS.set(cx, 1);
    for turn in [0, 2, 4, 6, 1, 3, 5, 7] {
        assert_eq!(WOKEN.receive(cx, Deadline::NOW), Ok(turn));
    }
}

/// The same generation comes back after 65,536 threads, but not right after the wrap.
fn old_names_stay_dead(cx: &ThreadCx) {
    let mut old = Vec::new();
    for _ in 0..6 {
        let id = sim::spawn("short", 5, |cx| {
            assert_eq!(cx.wait_notification(after(cx, 5)), Ok(2));
        });
        for &dead in &old {
            ThreadId::notify(dead, cx, 1);
            assert_eq!(dead.priority(), None);
        }
        assert_eq!(id.priority(), Some(Priority::new(5)));
        id.notify(cx, 2);
        assert_eq!(id.priority(), None, "it has ended");
        old.push(id);
    }
}

#[test]
fn number_wraps() {
    sim::boot(|cx| {
        first_come_first_served(cx);
        old_names_stay_dead(cx);
    });
}
