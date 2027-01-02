//! A Bluetooth device and two phones without a radio, on a simulated chip. There is one kernel for each test
//! file, so everything is in one test.
#![deny(warnings)]

#[path = "hosts/faults.rs"]
mod faults;
mod hosts;
#[path = "hosts/layout.rs"]
mod layout;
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
    hosts::run().await;
    layout::run().await;
    // Last, because answers that no phone reads stay in the memory for packets.
    faults::run().await;
    DONE.store(true, SeqCst);
}

#[test]
fn a_device_and_two_phones_then_layouts_and_faults() {
    sim::boot(|cx: &ThreadCx| {
        sim::spawn("executor", 5, |cx| {
            auris::run_tasks(cx, |spawner| spawner.spawn(all().unwrap()))
        });
        cx.sleep(Duration::from_millis(10_000));
        assert!(DONE.load(SeqCst), "stuck");
    });
}
