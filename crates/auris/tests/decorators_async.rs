//! An async main and tasks, in threads of a simulated chip. Time is virtual, so every time is exact.
#![deny(warnings)]

#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;

use std::sync::{Mutex, mpsc};

use auris::{
    Spawner, Thread, ThreadCx,
    embassy_futures::join::join,
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    embassy_time::{Instant, Timer},
};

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

/// Takes what was logged until the end of the test.
static DONE: Mutex<Option<mpsc::Sender<String>>> = Mutex::new(None);
static TOLD: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Logs the name of its thread and returns. Its tasks go on.
#[auris::main(priority = 5, stack = 2048, threads = [own_tasks, last])]
async fn first(spawner: Spawner) {
    spawner.spawn(tick("a", 10).unwrap());
    spawner.spawn(tick("b", 15).unwrap());
    Timer::after_millis(5).await;
    log(auris::info(auris_kernel::current_index().unwrap())
        .unwrap()
        .name);
}

#[auris::task(pool_size = 2)]
async fn tick(name: &'static str, every: u64) {
    loop {
        Timer::after_millis(every).await;
        log(name);
    }
}

/// A plain thread with tasks of its own.
#[auris::thread(priority = 6, stack = 2048)]
fn own_tasks(cx: ThreadCx) -> ! {
    auris::run_tasks(&cx, |spawner| spawner.spawn(listen().unwrap()))
}

#[auris::task]
async fn listen() -> ! {
    join(TOLD.wait(), Timer::after_millis(1)).await;
    log("told");
    core::future::pending().await
}

#[auris::thread(priority = 1, stack = 2048)]
fn last(cx: ThreadCx) -> ! {
    cx.sleep(auris::Duration::from_millis(12));
    TOLD.signal(());
    cx.sleep(auris::Duration::from_millis(20));
    // Read here, at an exact time. The simulation goes on after the message, and the tasks log more.
    let logged = LOG.lock().unwrap().join(" ");
    DONE.lock().unwrap().take().unwrap().send(logged).unwrap();
    cx.exit()
}

#[auris::main(priority = 1, stack = 1024)]
#[cfg(not(test))]
async fn another_main(_spawner: Spawner) {}

#[test]
fn main_and_its_tasks_run() {
    unsafe extern "Rust" {
        static AURIS_APP_THREADS: &'static [&'static Thread];
    }
    let (send, done) = mpsc::channel();
    *DONE.lock().unwrap() = Some(send);
    // SAFETY: the decorator of main defines it with this type.
    std::thread::spawn(|| auris_kernel::start(unsafe { AURIS_APP_THREADS }));
    // Long, because a busy computer can need 20 seconds for a test that does not hang.
    let logged = done
        .recv_timeout(std::time::Duration::from_secs(120))
        .expect("a thread hangs or has panicked");
    assert_eq!(logged, "first@5 a@10 told@12 b@15 a@20 b@30 a@30");
}
