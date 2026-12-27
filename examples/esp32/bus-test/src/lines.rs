//! A bus without any device: no answers, the real frequency, and lines that stay low.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_chip_esp32::{
    i2c::{Bus, Config, ConfigError, Error, I2c, Spin},
    interrupt::Source,
    pin::{Edge, Pull, take_edges},
    timer,
};
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};
use embedded_hal::i2c::I2c as _;

use crate::{CLOCK, DATA, check, pretend, wait_us};

/// What `on_edge` does at the edges of the clock line.
static MODE: AtomicU32 = AtomicU32::new(COUNT);
/// Notes when the clock rises.
const COUNT: u32 = 0;
/// Lets go of the data line at the fifth clock.
const LET_GO: u32 = 1;
pub const PRETEND: u32 = 2;

static CLOCKS: AtomicU32 = AtomicU32::new(0);
static FIRST: AtomicU32 = AtomicU32::new(0);
static NINTH: AtomicU32 = AtomicU32::new(0);

fn on_edge() {
    take_edges();
    let now = timer::now() as u32;
    let mode = MODE.load(Relaxed);
    if mode == PRETEND {
        return pretend::on_edge();
    }
    match CLOCKS.fetch_add(1, Relaxed) + 1 {
        1 => FIRST.store(now, Relaxed),
        5 if mode == LET_GO => DATA.set_pull(Pull::Up),
        9 => NINTH.store(now, Relaxed),
        _ => {}
    }
}

/// Starts counting clocks from 0, or pretending a device.
pub fn watch(mode: u32) {
    CLOCK.watch(None);
    DATA.watch(None);
    MODE.store(mode, Relaxed);
    CLOCKS.store(0, Relaxed);
    if mode == PRETEND {
        DATA.watch(Some(Edge::Both));
        CLOCK.watch(Some(Edge::Both));
    } else {
        CLOCK.watch(Some(Edge::Rising));
    }
}

pub fn unwatch() {
    CLOCK.watch(None);
    DATA.watch(None);
}

fn lines_are_free() -> bool {
    wait_us(20);
    CLOCK.read() && DATA.read()
}

pub fn bus(bus: Bus, frequency_hz: u32) -> I2c<Spin> {
    let config = Config {
        frequency_hz,
        ..Config::default()
    };
    I2c::new(bus, CLOCK, DATA, config, Spin).expect("the bus is not in use")
}

pub fn run() {
    // Above everything else, because a pretended device has to answer in time.
    interrupt::connect(Source::PINS, Level::Three, on_edge);
    let first = bus(Bus::Zero, 100_000);
    let again = I2c::new(Bus::Zero, CLOCK, DATA, Config::default(), Spin);
    check(
        matches!(again, Err(ConfigError::InUse)),
        "a bus has only one owner",
    );
    drop(first);

    for (which, name) in [
        (Bus::Zero, "bus 0 is empty, at 100 and 400 kHz"),
        (Bus::One, "bus 1 is empty, at 100 and 400 kHz"),
    ] {
        let mut wrong = 0;
        for frequency_hz in [100_000, 400_000] {
            let mut i2c = bus(which, frequency_hz);
            let from = timer::now();
            for address in 0x08..0x78 {
                let result = i2c.write(address, &[]);
                if result != Err(Error::NoDevice) || !lines_are_free() {
                    if wrong == 0 {
                        println!("first wrong at address {address:#04x}: {result:?}");
                    }
                    wrong += 1;
                }
            }
            let took = (timer::now() - from) / 112;
            println!("{frequency_hz} Hz: {took} us for each address, with 20 us of waiting");
        }
        println!("{wrong} of 224 wrong");
        check(wrong == 0, name);
    }
    frequency();
    stuck();
}

fn frequency() {
    let mut right = true;
    for wanted in [10_000, 50_000, 100_000] {
        let mut i2c = bus(Bus::Zero, wanted);
        watch(COUNT);
        let result = i2c.write(0x42, &[]);
        unwatch();
        let time = NINTH.load(Relaxed).wrapping_sub(FIRST.load(Relaxed));
        let clocks = CLOCKS.load(Relaxed);
        // Eight periods, seen by a clock that counts microseconds.
        let real = 8_000_000 / time.max(1);
        println!("{wanted} Hz: really {real} Hz, {clocks} clocks, {result:?}");
        // Not faster, except for what the measurement adds. Slower, because the line rises slowly.
        right &= result == Err(Error::NoDevice)
            && clocks >= 9
            && (wanted * 80 / 100..=wanted * 103 / 100).contains(&real);
    }
    check(right, "clock frequency on the pin");
}

fn stuck() {
    let mut i2c = bus(Bus::Zero, 100_000);

    DATA.set_pull(Pull::Down);
    wait_us(50);
    let results = [i2c.write(0x42, &[]), i2c.write(0x42, &[])];
    check(
        results == [Err(Error::DataStuck); 2],
        "data line that stays low",
    );
    watch(LET_GO);
    let result = i2c.write(0x42, &[]);
    unwatch();
    // Up to 6 to free the line and send a stop, 9 for the address, and 2 to free the bus after it.
    println!("{result:?} after {} clocks", CLOCKS.load(Relaxed));
    check(
        result == Err(Error::NoDevice) && lines_are_free(),
        "clocking frees the data line",
    );
    DATA.set_pull(Pull::Up);

    CLOCK.set_pull(Pull::Down);
    wait_us(50);
    let from = timer::now();
    let result = i2c.write(0x42, &[]);
    let took = timer::now() - from;
    println!("{result:?} after {took} us");
    check(
        result == Err(Error::ClockStuck) && (10_000..11_000).contains(&took),
        "clock line that stays low",
    );
    CLOCK.set_pull(Pull::Up);
    wait_us(50);
    check(
        i2c.write(0x42, &[]) == Err(Error::NoDevice) && lines_are_free(),
        "the bus works again afterwards",
    );
}
