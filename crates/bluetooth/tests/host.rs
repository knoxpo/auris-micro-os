//! The real Bluetooth host on our transport and our async layer, on a simulated chip.

#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;
mod two_hosts;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use auris_kernel::{Duration, ThreadCx};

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

#[embassy_executor::task]
async fn both() {
    two_hosts::run().await;
    DONE.store(true, SeqCst);
}

#[test]
fn two_hosts_connect_pair_and_talk() {
    sim::boot(|cx: &ThreadCx| {
        sim::spawn("executor", 5, |cx| {
            auris_async::run(cx, |spawner| spawner.spawn(both().unwrap()))
        });
        cx.sleep(Duration::from_millis(10_000));
        assert!(DONE.load(SeqCst), "stuck");
    });
}
