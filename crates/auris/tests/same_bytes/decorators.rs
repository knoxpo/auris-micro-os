//! The same program as by_hand.rs, with the decorators.
#![no_std]
#![no_main]

use auris::{CheckIn, Deadline, Duration, Priority, Semaphore, Supervisor, ThreadCx, println};

const STACK: usize = 2048;
static ALIVE: CheckIn = CheckIn::new("worker", Duration::from_millis(1000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]);
static ALARM: Semaphore = Semaphore::new(0);

#[auris::thread(priority = 5, stack = STACK)]
fn worker(cx: ThreadCx) -> ! {
    loop {
        ALIVE.check_in(&cx);
        cx.sleep(Duration::from_millis(230));
    }
}

#[auris::thread(priority = Priority::MAX.level(), stack = 1024)]
fn alarm(cx: ThreadCx) -> ! {
    loop {
        let _ = ALARM.acquire(&cx, Deadline::NEVER);
    }
}

#[auris::main(priority = 6, stack = 4096, threads = [worker, alarm], supervisor = SUPERVISOR)]
fn test(cx: ThreadCx) -> ! {
    loop {
        println!("running for {} us", cx.now().as_micros());
        ALARM.release(&cx);
        cx.sleep(Duration::from_millis(1000));
    }
}
