//! Takes signed updates over the cable, and prints text on the same line all the time.
//! `scripts/update_test.sh` runs the whole way: a build, a key, a signature and the transfer.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Duration, MAX_THREADS, Priority, Stack, Thread, ThreadCx, info, println,
    update::{self, NotReady, Product},
};

const PRODUCT: Product = Product {
    name: "update-test",
    board_revision: 1,
    epoch: 0,
    keys: &[(1, *include_bytes!(concat!(env!("OUT_DIR"), "/key.pub")))],
};
const NAME: &str = if cfg!(feature = "broken") {
    "broken"
} else if cfg!(feature = "loud") {
    "loud"
} else if cfg!(feature = "second") {
    "second"
} else {
    "first"
};

static UPDATE_STACK: Stack<{ update::STACK }> = Stack::new();
static UPDATES: Thread = Thread::new("updates", Priority::new(3), &UPDATE_STACK, updates);
static TEXT_STACK: Stack<4096> = Stack::new();
static TEXT: Thread = Thread::new("text", Priority::new(1), &TEXT_STACK, text);

auris::app!(UPDATES, TEXT);

fn updates(cx: ThreadCx) -> ! {
    update::over_cable(cx, &PRODUCT, ready)
}

/// Milliseconds since the start.
static NOW: AtomicU32 = AtomicU32::new(0);

/// The first version says no at the first offer, three times during the transfer, and for ten seconds
/// before the restart. That comes 1.5 s after the last part, so it is the first question that comes
/// more than one second after a yes.
fn ready() -> Result<(), NotReady> {
    static QUESTIONS: AtomicU32 = AtomicU32::new(0);
    /// 0 after a no.
    static LAST_YES: AtomicU32 = AtomicU32::new(0);
    static NOT_BEFORE: AtomicU32 = AtomicU32::new(0);
    if NAME != "first" {
        return Ok(());
    }
    let now = NOW.load(Relaxed);
    let last_yes = LAST_YES.swap(0, Relaxed);
    match QUESTIONS.fetch_add(1, Relaxed) {
        0 => return Err(NotReady::Busy),
        20..23 => return Err(NotReady::OutputActive),
        23.. if last_yes != 0 && now - last_yes > 1000 => {
            println!("update test: no restart for 10 s");
            NOT_BEFORE.store(now + 10_000, Relaxed);
        }
        _ => {}
    }
    if now < NOT_BEFORE.load(Relaxed) {
        return Err(NotReady::Busy);
    }
    LAST_YES.store(now, Relaxed);
    Ok(())
}

/// Never sleeps, so updates have to work beside a program that is always busy. It is also what the
/// emulator needs: that loses an alarm if two threads want to wake at nearly the same time.
///
/// How often it worked between two lines shows how much time it got.
fn text(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    let mut stack_used = 0;
    let mut worked = 0;
    loop {
        NOW.store((cx.now().as_micros() / 1000) as u32, Relaxed);
        if !cfg!(feature = "loud") && cx.now() < next {
            work();
            worked += 1;
            continue;
        }
        println!("update test: the {NAME} program runs, worked {worked} times");
        worked = 0;
        next += Duration::from_millis(200);
        let updates = (0..MAX_THREADS).filter_map(info);
        let used = updates
            .filter(|t| t.name == "updates")
            .map(|t| t.stack_used);
        let used = used.max().unwrap_or(0);
        if used > stack_used {
            println!("update test: the updates used {used} bytes of stack");
            stack_used = used;
        }
        if cfg!(feature = "broken") && next.as_micros() > 2_000_000 {
            panic!("this version is broken on purpose");
        }
    }
}

/// Takes about 1 ms.
fn work() {
    for i in 0..50_000u32 {
        core::hint::black_box(i);
    }
}
