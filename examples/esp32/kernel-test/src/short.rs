//! Waits that end now or within a few microseconds. The time is often up before the kernel has set
//! its alarm, and the thread has to wake all the same.
//!
//! The second timer, which the kernel does not use, ends a wait that the kernel has forgotten. So
//! this always ends.
//!
//! Also waits with a deadline that is ages away. If the alarm for one comes at once, the kernel sets
//! it again and again. No thread runs any more, and that test stands still.

use auris_chip_esp32::{cpu::cycles, interrupt::Source, second_timer};
use auris_kernel::*;
use auris_kernel_esp32::in_interrupt;
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

use crate::{
    mixed::{disturbed, interrupts, kinds, random},
    report,
};

const WAITS: u32 = 20_000;
/// Longer than any of the waits can take, in microseconds.
const LIMIT: u64 = 20_000;
/// So many are enough to know, and end the test early.
const TOO_MANY: u32 = 50;

/// Nobody releases it but the second timer.
static FORGOTTEN: Semaphore = Semaphore::new(0);

fn on_limit() {
    // Also ends the interrupt.
    second_timer::set_alarm(u64::MAX);
    // SAFETY: this is the handler of a level 1 interrupt.
    unsafe {
        in_interrupt(|isr| {
            FORGOTTEN.release_from_isr(isr);
        });
    }
}

/// Has to come before any other wait with a deadline. Otherwise the kernel's alarm is for that one.
pub fn far(cx: &ThreadCx) {
    second_timer::start();
    interrupt::connect(Source::SECOND_TIMER, Level::One, on_limit);
    let mut ok = true;
    // The latest first: after a wait that ended early, the kernel may still have the alarm for its
    // deadline, and would leave a later one out.
    for until in [u64::MAX - 1, i64::MAX as u64, 1 << 55, 1 << 52] {
        let from = second_timer::now();
        second_timer::set_alarm(from + LIMIT);
        let until = Deadline::at(Instant::from_micros(until));
        ok &= FORGOTTEN.acquire(cx, until).is_ok();
        ok &= second_timer::now() - from >= LIMIT;
    }
    report("a deadline that is ages away does not come", ok);
}

/// After [`far`], which starts the second timer.
pub fn run(cx: &ThreadCx) {
    let (mut waits, mut lost, mut early) = (0, 0, 0);
    let calls = || kinds()[1].iter().sum::<u32>();
    let (interrupts_before, calls_before) = (interrupts(), calls());
    disturbed(|| {
        while waits < WAITS && lost < TOO_MANY {
            waits += 1;
            let (from, delay) = (cycles(), random(480));
            while cycles().wrapping_sub(from) < delay {}
            second_timer::set_alarm(second_timer::now() + LIMIT);
            let until = cx.now() + Duration::from_micros(random(16).into());
            if FORGOTTEN.acquire(cx, Deadline::at(until)).is_ok() {
                lost += 1;
            }
            early += u32::from(cx.now() < until);
        }
        second_timer::set_alarm(u64::MAX);
    });
    println!("     of {waits} waits {lost} did not end by themselves, {early} ended early");
    let (came, waited) = (interrupts() - interrupts_before, calls() - calls_before);
    println!("     {waited} times a thread really waited, and {came} other interrupts came");
    report(
        "a wait of a few microseconds ends",
        (lost, early) == (0, 0) && waited >= WAITS / 4 && came >= 1_000,
    );
}
