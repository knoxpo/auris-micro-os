//! Takes signed updates over the cable, and prints text on the same line all the time.
//! `scripts/update_test.sh` runs the whole way: a build, a key, a signature and the transfer.
#![no_std]
#![no_main]

use auris::{
    Duration, MAX_THREADS, Priority, Stack, Thread, ThreadCx, info, println,
    update::{self, Product},
};

const PRODUCT: Product = Product {
    name: "update-test",
    board_revision: 1,
    epoch: 0,
    keys: &[(1, *include_bytes!(concat!(env!("OUT_DIR"), "/key.pub")))],
};
const NAME: &str = if cfg!(feature = "broken") {
    "broken"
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
    update::over_cable(cx, &PRODUCT, || Ok(()))
}

/// Never sleeps, so updates have to work beside a program that is always busy. It is also what the
/// emulator needs: that loses an alarm if two threads want to wake at nearly the same time.
fn text(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    let mut stack_used = 0;
    loop {
        if cx.now() < next {
            work();
            continue;
        }
        println!("update test: the {NAME} program runs");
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
