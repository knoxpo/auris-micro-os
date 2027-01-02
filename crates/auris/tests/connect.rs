//! The messages of Auris over Bluetooth: a device and two phones without a radio, on a simulated chip.
//! There is one kernel for each test file, so everything is in one test.
#![deny(warnings)]

#[path = "hosts/connect.rs"]
mod connect;
#[allow(dead_code, reason = "shared with the test of the hosts")]
mod hosts;
#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use auris::{Duration, ThreadCx};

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

static DONE: AtomicBool = AtomicBool::new(false);

#[auris::task]
async fn all() {
    connect::run().await;
    DONE.store(true, SeqCst);
}

#[test]
fn messages_between_a_device_and_two_phones() {
    sim::boot(|cx: &ThreadCx| {
        sim::spawn("executor", 5, |cx| {
            auris::run_tasks(cx, |spawner| spawner.spawn(all().unwrap()))
        });
        // The time is simulated, so this takes a few seconds.
        for _ in 0..1000 {
            cx.sleep(Duration::from_millis(1000));
            if DONE.load(SeqCst) {
                return;
            }
        }
        panic!("stuck");
    });
}
