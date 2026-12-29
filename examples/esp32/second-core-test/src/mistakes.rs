//! Mistakes with core 1 that must not compile, one for each feature `mistake-...`. `scripts/check.sh` builds each.
#![allow(unused_imports, reason = "each mistake needs other ones")]
use auris_kernel::{Deadline, Mutex, Stack, ThreadCx};
use auris_kernel_esp32::second_core::{self, SecondCoreCx, SecondCoreStack};

#[cfg(any(
    feature = "mistake-thread",
    feature = "mistake-context",
    feature = "mistake-end"
))]
static STACK: SecondCoreStack<4096> = SecondCoreStack::new();

/// The function of a thread on core 1.
#[cfg(feature = "mistake-thread")]
pub fn thread(cx: &ThreadCx) {
    fn sleeps(cx: ThreadCx) -> ! {
        cx.exit()
    }
    second_core::start(cx, &STACK, sleeps);
}

/// A lock of the kernel on core 1.
#[cfg(feature = "mistake-lock")]
pub fn lock(cx: SecondCoreCx) -> ! {
    static VALUE: Mutex<u32> = Mutex::new(0);
    loop {
        *VALUE.lock(&cx, Deadline::NEVER).unwrap() += 1;
    }
}

/// The context of a thread, taken along to core 1.
#[cfg(feature = "mistake-context")]
pub fn context(cx: &ThreadCx) {
    second_core::start(cx, &STACK, |_| {
        loop {
            cx.give_way();
        }
    });
}

/// A function that ends. Core 1 would have nothing to go on with.
#[cfg(feature = "mistake-end")]
pub fn end(cx: &ThreadCx) {
    fn ends(_: SecondCoreCx) {}
    second_core::start(cx, &STACK, ends);
}

/// A stack that a thread could have too.
#[cfg(feature = "mistake-stack")]
pub fn stack(cx: &ThreadCx, work: fn(SecondCoreCx) -> !) {
    static STACK: Stack<4096> = Stack::new();
    second_core::start(cx, &STACK, work);
}

/// Shared data without an atomic.
#[cfg(feature = "mistake-cell")]
pub static SHARED: core::cell::Cell<u32> = core::cell::Cell::new(0);
