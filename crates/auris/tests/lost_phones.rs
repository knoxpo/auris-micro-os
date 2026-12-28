//! What a program can measure about its connections, up to the moment when one is lost, on a simulated chip without a
//! radio. There is one kernel for each test file, so everything is in one test.
#![deny(warnings)]

#[allow(dead_code, reason = "shared with the test of the hosts")]
mod hosts;
#[path = "hosts/lost.rs"]
mod lost;
#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;
#[allow(dead_code, reason = "shared with the test of phones that take nothing")]
#[path = "hosts/stuck.rs"]
mod stuck;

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
    lost::run().await;
    DONE.store(true, SeqCst);
}

#[test]
fn a_program_can_measure_its_connections_until_one_is_lost() {
    sim::boot(|cx: &ThreadCx| {
        sim::spawn("executor", 5, |cx| {
            auris::run_tasks(cx, |spawner| spawner.spawn(all().unwrap()))
        });
        // The time is simulated, so this takes a few seconds.
        for _ in 0..10_000 {
            cx.sleep(Duration::from_millis(1000));
            if DONE.load(SeqCst) {
                return;
            }
        }
        panic!("stuck");
    });
}
