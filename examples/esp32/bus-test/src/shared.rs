//! Two threads that share a bus with a pretended device, as programs do with the board module.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_chip_esp32::i2c::{Bus, Config, ConfigError, Error, I2c as Controller, Spin};
use auris_kernel::{Deadline, Duration, Semaphore, ThreadCx};
use auris_kernel_esp32::i2c::I2cBus;
use auris_runtime_esp32::println;
use embedded_hal::i2c::I2c;

use crate::{
    CLOCK, DATA, check,
    device::ADDRESS,
    lines::{PRETEND, unwatch, watch},
};

/// The other controller, because a shared bus keeps its own for ever.
const BUS: I2cBus = I2cBus::new(Bus::One, CLOCK, DATA, Config::new(10_000));
/// A second one on the same controller, which it must not get.
const FASTER: I2cBus = I2cBus::new(Bus::One, CLOCK, DATA, Config::new(100_000));
const ROUNDS: u32 = 20;

static GO: Semaphore = Semaphore::new(0);
static DONE: Semaphore = Semaphore::new(0);
static RIGHT: AtomicU32 = AtomicU32::new(0);

/// Writes to four places of its own and reads them back. The device has one pointer to the place,
/// so a transfer in the middle of another would bring wrong bytes.
fn rounds(cx: &ThreadCx, place: u8) -> u32 {
    let mut i2c = BUS.in_thread(cx);
    let mut right = 0;
    for round in 0..ROUNDS as u8 {
        let sent = [place, round, place ^ round, !round, place];
        let mut got = [0; 4];
        let written = i2c.write(ADDRESS, &sent);
        let read = i2c.write_read(ADDRESS, &[place], &mut got);
        right += u32::from(written.is_ok() && read.is_ok() && got == sent[1..]);
    }
    right
}

pub fn partner(cx: ThreadCx) -> ! {
    let _ = GO.acquire(&cx, Deadline::NEVER);
    RIGHT.store(rounds(&cx, 40), Relaxed);
    DONE.release(&cx);
    cx.exit()
}

pub fn run(cx: &ThreadCx) {
    let own = Controller::new(Bus::One, CLOCK, DATA, Config::new(10_000), Spin);
    let refused = BUS.in_thread(cx).write(ADDRESS, &[0]);
    println!("{refused:?}");
    check(
        own.is_ok() && refused == Err(Error::InUse),
        "a shared bus is refused while somebody has its controller",
    );
    drop(own);

    watch(PRETEND);
    GO.release(cx);
    let mine = rounds(cx, 8);
    let end = Deadline::at(cx.now() + Duration::from_millis(5_000));
    let done = DONE.acquire(cx, end).is_ok();
    let second = FASTER.in_thread(cx).write(ADDRESS, &[0]);
    let third = Controller::new(Bus::One, CLOCK, DATA, Config::new(10_000), Spin);
    let refused = second == Err(Error::InUse) && matches!(third, Err(ConfigError::InUse));
    let still = rounds(cx, 8);
    unwatch();
    let others = RIGHT.load(Relaxed);
    println!("{mine} and {others} of {ROUNDS} rounds right");
    check(
        done && mine == ROUNDS && others == ROUNDS,
        "two threads that share a bus",
    );
    check(
        refused && still == ROUNDS,
        "a second user of the controller is refused, and disturbs nobody",
    );
}
