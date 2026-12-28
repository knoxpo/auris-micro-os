//! The same program as decorators.rs, with the code that the decorators make. proposals/decorators.md
//! describes it. `app!` takes the threads, so a change there is noticed too.
#![no_std]
#![no_main]

use auris::{
    CheckIn, Deadline, Duration, Priority, Semaphore, Stack, Supervisor, Thread, ThreadCx, println,
};

const STACK: usize = 2048;
static ALIVE: CheckIn = CheckIn::new("worker", Duration::from_millis(1000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]);
static ALARM: Semaphore = Semaphore::new(0);

fn worker(cx: ThreadCx) -> ! {
    loop {
        ALIVE.check_in(&cx);
        cx.sleep(Duration::from_millis(230));
    }
}

#[allow(non_camel_case_types)]
enum worker {}
impl worker {
    const STACK: usize = STACK;
    const PRIORITY: Priority = Priority::new(5);
    const ENTRY: fn(ThreadCx) -> ! = worker;
    pub const THREAD: &'static Thread = {
        static STACK: Stack<{ worker::STACK }> = Stack::new();
        static THREAD: Thread = Thread::new("worker", worker::PRIORITY, &STACK, worker::ENTRY);
        &THREAD
    };
}

fn alarm(cx: ThreadCx) -> ! {
    loop {
        let _ = ALARM.acquire(&cx, Deadline::NEVER);
    }
}

#[allow(non_camel_case_types)]
enum alarm {}
impl alarm {
    const STACK: usize = 1024;
    const PRIORITY: Priority = Priority::new(Priority::MAX.level());
    const ENTRY: fn(ThreadCx) -> ! = alarm;
    pub const THREAD: &'static Thread = {
        static STACK: Stack<{ alarm::STACK }> = Stack::new();
        static THREAD: Thread = Thread::new("alarm", alarm::PRIORITY, &STACK, alarm::ENTRY);
        &THREAD
    };
}

fn test(cx: ThreadCx) -> ! {
    loop {
        println!("running for {} us", cx.now().as_micros());
        ALARM.release(&cx);
        cx.sleep(Duration::from_millis(1000));
    }
}

#[allow(non_camel_case_types)]
enum test {}
impl test {
    const STACK: usize = 4096;
    const PRIORITY: Priority = Priority::new(6);
    const ENTRY: fn(ThreadCx) -> ! = test;
    pub const THREAD: &'static Thread = {
        static STACK: Stack<{ test::STACK }> = Stack::new();
        static THREAD: Thread = Thread::new("test", test::PRIORITY, &STACK, test::ENTRY);
        &THREAD
    };
}
auris::app!(test::THREAD, worker::THREAD, alarm::THREAD; supervisor = SUPERVISOR);
