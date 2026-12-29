//! A device that remembers phones, with the real Bluetooth host on both sides, simulated radio and simulated
//! flash. There is one kernel for each test file, so everything is in one test.
#![deny(warnings)]

#[path = "keys/aes.rs"]
mod aes;
#[path = "keys/air.rs"]
mod air;
#[path = "keys/cases.rs"]
mod cases;
#[path = "keys/faults.rs"]
mod faults;
#[path = "../../storage/tests/sim/mod.rs"]
mod flash;
#[path = "keys/person.rs"]
mod person;
#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;
#[path = "keys/world.rs"]
mod world;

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
    aes::check();
    faults::run().await;
    cases::run().await;
    DONE.store(true, SeqCst);
}

#[test]
fn a_known_phone_comes_back_and_a_new_one_does_not_get_in() {
    sim::boot(|cx: &ThreadCx| {
        sim::spawn("executor", 5, |cx| {
            auris::run_tasks(cx, |spawner| spawner.spawn(all().unwrap()))
        });
        sim::spawn("storage", 4, world::store);
        for _ in 0..600 {
            cx.sleep(Duration::from_millis(1_000));
            if DONE.load(SeqCst) {
                return;
            }
        }
        panic!("stuck");
    });
}
