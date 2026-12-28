//! Whether the watchdog counts from zero after `start` and `feed`, also if it ran before. If it does
//! not, its count can be behind the new time already, and then it does not come for hours.

use auris_chip_esp32::{cpu, random, reg, reset, timer, watchdog};
use auris_runtime_esp32::println;

use crate::{check, wait_us};

const CONFIG0: usize = 0x3FF4_808C;
const STAGE0_TIMEOUT: usize = 0x3FF4_8090;
const PROTECT: usize = 0x3FF4_80A4;
const KEY: u32 = 0x50D8_3AA1;
const INTERRUPTS: usize = 0x3FF4_8040;
const INTERRUPTS_CLEAR: usize = 0x3FF4_8048;
const WATCHDOG: u32 = 1 << 3;

const ROUNDS: u32 = 200;

/// Makes the watchdog end after 10 ms instead of its time, and with a note instead of a reset.
/// Returns whether it does.
fn comes() -> bool {
    // SAFETY: this only changes the watchdog, which nothing else uses now. No handler is connected.
    unsafe {
        reg::write(PROTECT, KEY);
        reg::write(STAGE0_TIMEOUT, 1_500);
        // Stage 0 only raises its interrupt.
        reg::write(CONFIG0, reg::read(CONFIG0) & !(7 << 28) | 1 << 28);
        reg::write(PROTECT, 0);
        reg::write(INTERRUPTS_CLEAR, WATCHDOG);
        let from = timer::now();
        while timer::now() - from < 25_000 {
            if reg::read(INTERRUPTS) & WATCHDOG != 0 {
                // Earlier would be wrong too. The clock of the watchdog is not exact.
                return timer::now() - from > 7_000;
            }
        }
    }
    false
}

pub fn run() {
    if reset::emulated() {
        println!("skip the watchdog: the emulator has none that works");
        return;
    }
    let again: [(fn(), &str); 3] = [
        (
            || watchdog::start(1),
            "watchdog that runs can be started anew",
        ),
        (
            || {
                watchdog::stop();
                watchdog::start(1);
            },
            "watchdog can be stopped and started",
        ),
        (watchdog::feed, "watchdog counts from zero after a feed"),
    ];
    for (again, name) in again {
        let mut lost = 0;
        for _ in 0..ROUNDS {
            watchdog::start(60);
            // Its count is behind 10 ms then, at any moment of its slow clock.
            wait_us(14_000);
            let (from, moment) = (cpu::cycles(), random::weak_word() % 4_800);
            while cpu::cycles().wrapping_sub(from) < moment {}
            again();
            lost += u32::from(!comes());
        }
        println!("{lost} of {ROUNDS} lost");
        check(lost == 0, name);
    }
}
