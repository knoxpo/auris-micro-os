//! 1-Wire with three temperature sensors that the same chip pretends. An interrupt at each edge of the
//! line plays all of them, and their answers go out through the pull of the pin.

use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{
    cpu,
    one_wire::OneWire,
    pin::{Edge, Pin, Pull, take_edges},
    timer,
};
use auris_ds18b20::{Ds18b20, FAMILY};
use auris_kernel::{Duration, ThreadCx};
use auris_kernel_esp32::one_wire::{OneWireBus, ThreadOneWire};
use auris_one_wire::{
    Address, Bus, Error, Search, checksum,
    simulated::{Device, Line},
};
use auris_runtime_esp32::println;
use embedded_hal::delay::DelayNs;

use crate::{LINE, SECOND, check, others_count, wait_us};

/// Sixteenths of a degree.
const RAW: [i16; 3] = [0x0191, -8, 0x0550];

struct Shared(UnsafeCell<Line<3>>);
// SAFETY: only `with_line` reaches the content, with interrupts masked, and one core runs.
unsafe impl Sync for Shared {}
static DEVICES: Shared = Shared(UnsafeCell::new(devices()));

/// Before their first measurement. After it they differ, and then all of them together answer nonsense.
const fn devices() -> Line<3> {
    Line::new([
        Device::new(FAMILY, [1, 2, 3, 4, 5, 6], RAW[0]),
        Device::new(FAMILY, [1, 2, 3, 4, 5, 7], RAW[1]),
        Device::new(FAMILY, [0xFF, 0, 0, 0, 0, 0x80], RAW[2]),
    ])
}

fn with_line<R>(work: impl FnOnce(&mut Line<3>) -> R) -> R {
    // SAFETY: nothing else can have a reference meanwhile, because no `work` calls this again.
    cpu::masked(|| work(unsafe { &mut *DEVICES.0.get() }))
}

/// The pins of the two buses. One after the other has the devices.
const LINES: [Pin; 2] = [LINE, SECOND];
static BUS: AtomicU32 = AtomicU32::new(0);

/// The pin with the devices. In the handler, so not a function in flash.
#[inline(always)]
fn line() -> Pin {
    if BUS.load(Relaxed) == 0 { LINE } else { SECOND }
}

/// Without it, the handler only counts.
static PRETEND: AtomicBool = AtomicBool::new(false);
static EDGES: AtomicU32 = AtomicU32::new(0);
/// Whether a device pulls the line low in the next bit. Ready before, because there is little time.
static PULLS: AtomicBool = AtomicBool::new(false);
/// The line was still low at the end of the last visit, and since when it is.
static LOW: AtomicBool = AtomicBool::new(false);
static FELL: AtomicU32 = AtomicU32::new(0);

pub fn edges() -> u32 {
    EDGES.load(Relaxed)
}

fn wait_until(start: u32, us: u32) {
    while (timer::now() as u32).wrapping_sub(start) < us {}
}

/// The handler of all pins. In RAM, because the flash can be too slow for the answer to a bit.
#[unsafe(link_section = ".rwtext.pulse_test.on_edge")]
pub fn on_edge() {
    // The last visit clears its edges right before it returns. That takes a moment to arrive, so the
    // handler can come once more for nothing. On the ESP32, it did so after each bit.
    if take_edges() == 0 {
        return;
    }
    let line = line();
    let pulls = PULLS.load(Relaxed);
    if PRETEND.load(Relaxed) && pulls && !LOW.load(Relaxed) {
        line.set_pull(Pull::Down);
    }
    let now = timer::now() as u32;
    EDGES.fetch_add(1, Relaxed);
    if !PRETEND.load(Relaxed) {
        return;
    }
    if LOW.load(Relaxed) {
        // The line rose. After a long time, that was a reset, and the devices say that they are there.
        LOW.store(false, Relaxed);
        if now.wrapping_sub(FELL.load(Relaxed)) > 300 {
            with_line(|devices| devices.devices.iter_mut().for_each(Device::reset));
            PULLS.store(false, Relaxed);
            wait_until(now, 30);
            line.set_pull(Pull::Down);
            wait_until(now, 150);
            line.set_pull(Pull::Up);
            wait_until(now, 155);
        }
    } else {
        // A bit has begun. A device looks at the line about 30 us later, and holds it for as long.
        wait_until(now, 30);
        let high = line.read();
        if pulls {
            line.set_pull(Pull::Up);
        }
        FELL.store(now, Relaxed);
        // If a device pulls, the line is only low because of that, or it does not matter.
        LOW.store(!high && !pulls, Relaxed);
        let next = with_line(|devices| {
            devices.slot(high || pulls);
            devices.devices.iter().any(Device::pulls)
        });
        PULLS.store(next, Relaxed);
        wait_until(now, 40);
    }
    take_edges();
}

fn pretend(on: bool) {
    let line = line();
    line.watch(None);
    line.set_pull(Pull::Up);
    wait_us(20);
    PULLS.store(false, Relaxed);
    LOW.store(false, Relaxed);
    PRETEND.store(on, Relaxed);
    line.watch(on.then_some(Edge::Both));
}

struct Sleep<'a>(&'a ThreadCx);
impl DelayNs for Sleep<'_> {
    fn delay_ns(&mut self, ns: u32) {
        let us = u64::from(ns.div_ceil(1000));
        self.0.sleep(Duration::from_micros(us));
    }
}

/// Every byte value goes to the memory of all devices and comes back.
fn bytes(bus: &mut ThreadOneWire) -> Result<u32, Error> {
    let mut right = 0;
    for byte in 0..=u8::MAX {
        bus.select(None)?;
        bus.write(&[0x4E, byte, !byte, 0x7F])?;
        bus.select(None)?;
        bus.write(&[0xBE])?;
        let mut memory = [0; 9];
        bus.read(&mut memory)?;
        // The first two bytes are the temperature, which is the same before the first measurement.
        right += u32::from(memory[2..5] == [byte, !byte, 0x7F] && checksum(&memory) == 0);
    }
    Ok(right)
}

fn search(bus: &mut ThreadOneWire) -> Result<[Option<Address>; 4], Error> {
    let mut search = Search::new();
    let mut found = [None; 4];
    for place in &mut found {
        *place = search.next(bus)?;
    }
    Ok(found)
}

/// One bus begins to send at the moment at which the signal of the other one ends. If the hardware
/// gives the end of a receiver precedence over a sender, the bus sends nothing or something else.
pub fn two_buses(cx: &ThreadCx) {
    const TRIES: u32 = 12_000;
    let mut buses = [OneWire::new(0, LINE), OneWire::new(1, SECOND)];
    wait_us(20);
    let mut all = 0;
    for first in 0..2 {
        let [one, two] = &mut buses;
        let (ends, begins) = if first == 0 { (one, two) } else { (two, one) };
        let (mut wrong, mut others) = (0, 0);
        for n in 0..TRIES {
            let mut result = None;
            let start = cpu::cycles();
            // A 1 is low for 6 us, and the signal is over 100 us later. So this goes through all moments
            // from 100 to 112 us after the start.
            let sent = ends.exchange(1, 1, |_| {
                if result.is_none() {
                    let at = 240 * 100 + n * 7 % (240 * 12);
                    while cpu::cycles().wrapping_sub(start) < at {}
                    result = Some(begins.exchange(0b01, 2, |_| {}));
                }
            });
            wrong += u32::from(result != Some(Ok(0b01)));
            others += u32::from(sent != Ok(1));
            if n % 500 == 0 {
                cx.sleep(Duration::from_millis(1));
            }
        }
        println!(
            "bus {} begins at the end of bus {first}: {wrong} and {others} of {TRIES} wrong",
            1 - first
        );
        all += wrong + others;
    }
    check(all == 0, "a bus is not disturbed by the end of the other");
    drop(buses);
    SECOND.input(Pull::None);
}

/// The same devices on one bus after the other.
pub fn run(cx: &ThreadCx) {
    for number in 0..2 {
        println!("1-Wire bus {number}");
        BUS.store(number, Relaxed);
        one_bus(cx, number as u8);
    }
}

fn one_bus(cx: &ThreadCx, number: u8) {
    let pin = LINES[usize::from(number)];
    let shared = OneWireBus::new(number, pin);
    let mut bus = shared.in_thread(cx);
    pin.watch(None);
    wait_us(20);
    check(pin.read(), "the 1-Wire line is free at first");
    check(bus.reset() == Err(Error::NoDevice), "nobody answers");
    let (alone, busy) = others_count(cx, |_| {
        (0..=u8::MAX).fold(true, |alone, byte| {
            alone & (bus.exchange(byte, 8) == Ok(byte))
        })
    });
    check(alone, "every byte comes back as it was sent");
    // The same thread while this one does nothing but sleep.
    let ((), asleep) = others_count(cx, |cx| cx.sleep(Duration::from_millis(100)));
    let share = busy * 100 / asleep.max(1);
    println!("another thread got {share} % of the processor meanwhile");
    check(share >= 80, "the thread sleeps while the bus works");
    // Many times, because one reset is over in about a millisecond.
    let (nobody, busy) = others_count(cx, |_| {
        (0..100).fold(true, |nobody, _| {
            nobody & (bus.reset() == Err(Error::NoDevice))
        })
    });
    let share = busy * 100 / asleep.max(1);
    println!("another thread got {share} % of the processor during 100 resets");
    check(
        nobody && share >= 80,
        "the thread sleeps while the bus resets",
    );
    pin.set_pull(Pull::Down);
    wait_us(20);
    let shorted = bus.reset() == Err(Error::Shorted) && bus.write(&[1]) == Err(Error::Shorted);
    check(shorted, "a line that stays low is shorted");
    pin.set_pull(Pull::Up);
    wait_us(20);

    with_line(|line| *line = devices());
    pretend(true);
    // So that the handler is in the cache.
    let _ = bus.reset();
    let _ = bus.write(&[0xCC, 0]);
    check(bus.reset() == Ok(()), "a device answers");
    let result = bytes(&mut bus);
    println!("bytes: {result:?}");
    check(result == Ok(256), "every byte goes to a device and back");

    let start = cx.now();
    let result = search(&mut bus);
    let took = (cx.now() - start).as_micros();
    println!("search in {took} us: {result:?}");
    let expected = with_line(|line| line.devices.each_ref().map(Device::address));
    let all = result.is_ok_and(|found| {
        let there = |address| found.iter().flatten().any(|f| f.bytes() == address);
        found[3].is_none() && expected.into_iter().all(there)
    });
    check(all, "the search finds all three");

    let mut right = true;
    for (address, raw) in expected.into_iter().zip(RAW) {
        let address = Address::new(address).expect("has its checksum");
        let value = Ds18b20::with_address(&mut bus, address).measure(&mut Sleep(cx));
        println!("{address:?}: {value:?}");
        let expected = (i32::from(raw) * 125).div_euclid(2);
        right &= value.is_ok_and(|v| v.millicelsius == expected);
    }
    check(right, "the sensor driver reads each of them");
    pretend(false);
    check(bus.reset() == Err(Error::NoDevice), "they are gone again");
    drop(bus);
    let again = shared.in_thread(cx).reset();
    check(again == Err(Error::NoDevice), "the bus can be taken again");
}
