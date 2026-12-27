//! The executor in threads of a simulated chip. Time is virtual, so every time is exact. If a
//! wake-up gets lost, the simulation says that every thread waits forever.

#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;

use std::sync::Mutex;

use auris_kernel::{Deadline, Duration, Semaphore, ThreadCx};
use embassy_executor::task;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embassy_time::{Instant, Timer, with_timeout};

struct Simulated;
critical_section::set_impl!(Simulated);
// SAFETY: the simulation runs one thread at a time, and switches none while interrupts are masked.
unsafe impl critical_section::Impl for Simulated {
    unsafe fn acquire() -> usize {
        sim::mask().into()
    }
    unsafe fn release(before: usize) {
        sim::unmask(before != 0);
    }
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Also says when, in milliseconds since the reset.
fn log(text: &str) {
    let now = Instant::now().as_millis();
    LOG.lock().unwrap().push(format!("{text}@{now}"));
}
fn take() -> String {
    std::mem::take(&mut *LOG.lock().unwrap()).join(" ")
}

static SENT: Channel<CriticalSectionRawMutex, &str, 4> = Channel::new();
static TOLD: Semaphore = Semaphore::new(0);

#[task(pool_size = 2)]
async fn ticks(name: &'static str, every: u64) {
    let mut next = Instant::now();
    for _ in 0..3 {
        next += embassy_time::Duration::from_millis(every);
        Timer::at(next).await;
        log(name);
    }
}

#[task]
async fn listen() {
    loop {
        match with_timeout(embassy_time::Duration::from_millis(50), SENT.receive()).await {
            Ok(from) => log(from),
            Err(_) => log("nothing"),
        }
    }
}

#[test]
fn run() {
    sim::boot(|cx: &ThreadCx| {
        let wait = |ms| cx.sleep(Duration::from_millis(ms));
        sim::spawn("executor", 5, |cx| {
            auris_async::run(cx, |spawner| {
                spawner.spawn(ticks("a", 10).unwrap());
                spawner.spawn(ticks("b", 15).unwrap());
            })
        });
        // This thread is less urgent, so it only runs while the executor sleeps.
        wait(1);
        log("test");
        wait(49);
        assert_eq!(take(), "test@1 a@10 b@15 a@20 b@30 a@30 b@45");

        // Another executor, and wake-ups from every kind of place.
        sim::spawn("listener", 6, |cx| {
            auris_async::run(cx, |spawner| spawner.spawn(listen().unwrap()))
        });
        wait(1);
        SENT.try_send("thread").unwrap();
        log("next");
        wait(1);
        sim::interrupt(|_| {
            SENT.try_send("handler").unwrap();
            log("in handler");
        });
        wait(1);
        sim::masked(|| {
            SENT.try_send("masked").unwrap();
            log("in masked");
        });
        sim::spawn("urgent", 9, |cx| {
            TOLD.acquire(cx, Deadline::NEVER).unwrap();
            SENT.try_send("urgent").unwrap();
            log("in urgent");
        });
        wait(1);
        TOLD.release(cx);
        wait(60);
        assert_eq!(
            take(),
            "thread@51 next@51 in handler@52 handler@52 in masked@53 masked@53 \
             in urgent@54 urgent@54 nothing@104"
        );
    });
}
