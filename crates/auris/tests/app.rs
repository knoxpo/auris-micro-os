//! What a program writes, compiled for this computer.
#![deny(unsafe_code)]

use auris::{Priority, Stack, Thread, ThreadCx};

static STACKS: [Stack<1024>; 2] = [const { Stack::new() }; 2];
static ONE: Thread = Thread::new("one", Priority::new(1), &STACKS[0], idle);
mod inner {
    pub static TWO: auris::Thread =
        auris::Thread::new("two", auris::Priority::MAX, &super::STACKS[1], super::idle);
}

fn idle(_: ThreadCx) -> ! {
    unreachable!("the kernel never starts here")
}

auris::app!(ONE, inner::TWO);

#[test]
#[allow(unsafe_code)]
fn the_port_finds_the_threads_in_order() {
    unsafe extern "Rust" {
        static AURIS_APP_THREADS: &'static [&'static Thread];
    }
    // SAFETY: `app!` above defines it with this type.
    let threads = unsafe { AURIS_APP_THREADS };
    assert_eq!(threads.len(), 2);
    assert!(std::ptr::eq(threads[0], &ONE));
    assert!(std::ptr::eq(threads[1], &inner::TWO));
}

/// `esp-hal` will be replaced, and that must not change any program.
#[test]
fn hello_names_no_espressif_package() {
    for file in [
        include_str!("../../../examples/esp32/hello/src/main.rs"),
        include_str!("../../../examples/esp32/hello/build.rs"),
        include_str!("../../../examples/esp32/hello/Cargo.toml"),
    ] {
        assert!(!file.contains("esp-") && !file.contains("esp_"));
    }
}
