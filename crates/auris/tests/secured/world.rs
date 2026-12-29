//! One device with its two threads, and the phones around it.

#[path = "../keys/aes.rs"]
#[allow(dead_code, reason = "shared with the test of the stored keys")]
pub mod aes;
#[path = "../keys/air.rs"]
#[allow(dead_code, reason = "shared with the test of the stored keys")]
pub mod air;
#[path = "device.rs"]
pub mod device;
#[path = "fan.rs"]
#[allow(dead_code, reason = "only `reconnect.rs` has a product")]
pub mod fan;
#[path = "../../../storage/tests/sim/mod.rs"]
pub mod flash;
#[path = "../../../pairing/tests/common/app.rs"]
#[allow(dead_code, reason = "shared with the tests of the pairing")]
pub mod label;
#[path = "../keys/person.rs"]
#[allow(dead_code, reason = "shared with the test of the stored keys")]
pub mod person;
#[path = "phone.rs"]
pub mod phone;
#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../../kernel/tests/sim/mod.rs"]
mod sim;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use auris::{
    __embassy_executor::{SpawnError, SpawnToken},
    Duration, ThreadCx,
};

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

/// The task of the test has come to its end.
pub fn done() {
    DONE.store(true, SeqCst);
}

#[auris::task]
async fn door() {
    device::doors().await;
}

/// Runs this task in the thread of Bluetooth until it calls [`done`]. The door has a less urgent thread.
pub fn run<S: 'static>(all: fn() -> Result<SpawnToken<S>, SpawnError>) {
    run_with(all, door);
}

/// The same with another door.
pub fn run_with<S: 'static, T: 'static>(
    all: fn() -> Result<SpawnToken<S>, SpawnError>,
    door: fn() -> Result<SpawnToken<T>, SpawnError>,
) {
    // Hundreds of proofs, with two hosts for each.
    sim::boot_for(600, move |cx: &ThreadCx| {
        sim::spawn("bluetooth", 5, move |cx| {
            auris::run_tasks(cx, |spawner| spawner.spawn(all().unwrap()))
        });
        sim::spawn("door", 3, move |cx| {
            auris::run_tasks(cx, |spawner| spawner.spawn(door().unwrap()))
        });
        for _ in 0..100_000 {
            cx.sleep(Duration::from_millis(1_000));
            if DONE.load(SeqCst) {
                return;
            }
        }
        panic!("stuck");
    });
}
