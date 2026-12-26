//! Transfers with a device that the same chip pretends: an interrupt at each edge of the two lines
//! tells `device.rs` the levels, and its answers go out through the pulls of the data pin. At
//! 10 kHz there is enough time for that.

use core::{
    cell::UnsafeCell,
    future::Future,
    pin::{Pin, pin},
    ptr,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, RawWaker, RawWakerVTable, Waker},
};

use auris_chip_esp32::{
    cpu,
    i2c::{Bus, Config, Error, I2c, Spin, Wait},
    pin::Pull,
    timer,
};
use auris_kernel::ThreadCx;
use auris_kernel_esp32::i2c::Sleep;
use auris_runtime_esp32::println;
use embedded_hal::i2c::{I2c as _, Operation};

use crate::{
    CLOCK, DATA, OTHER_RUNS, check,
    device::{ADDRESS, Device},
    lines::{PRETEND, unwatch, watch},
    wait_us,
};

struct Shared(UnsafeCell<Device>);
// SAFETY: only `with_device` reaches the content, with interrupts masked, and one core runs.
unsafe impl Sync for Shared {}
static DEVICE: Shared = Shared(UnsafeCell::new(Device::new()));

fn with_device<R>(work: impl FnOnce(&mut Device) -> R) -> R {
    // SAFETY: nothing else can have a reference meanwhile, because no `work` calls this again.
    cpu::masked(|| work(unsafe { &mut *DEVICE.0.get() }))
}

/// Whether the device lets the data line go.
static FREE: AtomicBool = AtomicBool::new(true);
/// The device will hold the clock line low from the next time it falls.
static HOLD: AtomicBool = AtomicBool::new(false);
/// Since when it does, in microseconds, or 0.
static HELD_SINCE: AtomicU32 = AtomicU32::new(0);

pub fn on_edge() {
    let clock = CLOCK.read();
    if !clock && HOLD.swap(false, Relaxed) {
        CLOCK.set_pull(Pull::Down);
        HELD_SINCE.store(timer::now() as u32, Relaxed);
    }
    let free = with_device(|device| device.on_change(clock, DATA.read()));
    if FREE.swap(free, Relaxed) != free {
        DATA.set_pull(if free { Pull::Up } else { Pull::Down });
    }
}

/// Waits like `Spin`, and ends the holding after this many microseconds.
struct LetGoAfter(u32);

impl Wait for LetGoAfter {
    fn wait(&mut self, _bus: Bus, _until: u64) {
        let since = HELD_SINCE.load(Relaxed);
        if since != 0 && (timer::now() as u32).wrapping_sub(since) > self.0 {
            HELD_SINCE.store(0, Relaxed);
            CLOCK.set_pull(Pull::Up);
        }
    }
}

pub fn bus<W>(wait: W) -> I2c<W> {
    let config = Config {
        frequency_hz: 10_000,
        ..Config::default()
    };
    I2c::new(Bus::Zero, CLOCK, DATA, config, wait).expect("the bus is not in use")
}

/// Set by `waker`.
pub static WOKEN: AtomicBool = AtomicBool::new(false);

/// Its functions are in flash, like those of most programs.
pub fn waker() -> Waker {
    static TABLE: RawWakerVTable = RawWakerVTable::new(
        |_| RawWaker::new(ptr::null(), &TABLE),
        |_| WOKEN.store(true, Relaxed),
        |_| WOKEN.store(true, Relaxed),
        |_| {},
    );
    // SAFETY: the functions use only a static, never the pointer, and may run anywhere.
    unsafe { Waker::from_raw(RawWaker::new(ptr::null(), &TABLE)) }
}

fn block_on<F: Future>(future: F) -> Option<F::Output> {
    WOKEN.store(true, Relaxed);
    finish(pin!(future))
}

/// Polls only after a wake-up, so a missing one is found. `None` if it takes over a second.
pub fn finish<F: Future>(mut future: Pin<&mut F>) -> Option<F::Output> {
    let waker = waker();
    let end = timer::now() + 1_000_000;
    while timer::now() < end {
        if WOKEN.swap(false, Relaxed)
            && let Poll::Ready(output) = future.as_mut().poll(&mut Context::from_waker(&waker))
        {
            return Some(output);
        }
    }
    None
}

/// 50 bytes: more than the controller can hold at once.
fn data(start: u8) -> [u8; 51] {
    let mut bytes = core::array::from_fn(|n| start.wrapping_add(n as u8 * 41));
    bytes[0] = 4;
    bytes
}

/// The device accepts this many more bytes, not counting addresses.
pub fn accept(bytes: usize) {
    with_device(|device| device.accepts = bytes);
}

fn starts_and_stops() -> (u32, u32) {
    with_device(|device| (device.starts, device.stops))
}

pub fn run(cx: &ThreadCx) {
    blocking();
    asynchronous();
    sleeping(cx);
    stretching();
}

fn blocking() {
    let mut i2c = bus(Spin);
    watch(PRETEND);
    let before = starts_and_stops();
    let sent = data(3);
    let mut got = [0; 50];
    let written = i2c.write(ADDRESS, &sent);
    let read = i2c.write_read(ADDRESS, &[4], &mut got);
    wait_us(100);
    let after = starts_and_stops();
    println!("write: {written:?}, read: {read:?}");
    check(
        written.is_ok() && read.is_ok() && got == sent[1..],
        "50 bytes to a pretended device and back",
    );
    let (starts, stops) = (after.0 - before.0, after.1 - before.1);
    println!("{starts} starts and {stops} stops");
    check((starts, stops) == (3, 2), "one repeated start");

    let (mut one, mut two) = ([0; 1], [0; 33]);
    let result = i2c.transaction(
        ADDRESS,
        &mut [
            Operation::Write(&[4]),
            Operation::Read(&mut one),
            Operation::Read(&mut two),
        ],
    );
    check(
        result.is_ok() && one == sent[1..2] && two == sent[2..35],
        "two reads in a row become one",
    );
    check(
        i2c.write(ADDRESS + 1, &[1]) == Err(Error::NoDevice),
        "wrong address",
    );

    accept(5);
    let refused = i2c.write(ADDRESS, &sent);
    accept(usize::MAX);
    let next = i2c.write_read(ADDRESS, &[10], &mut one);
    println!("{refused:?}, then {next:?}");
    check(
        refused == Err(Error::Refused) && next.is_ok() && one == sent[7..8],
        "byte that the device refuses",
    );

    // The controller reports each of these only in the step after the one that failed.
    let read = i2c.read(ADDRESS + 1, &mut one);
    println!("read from a wrong address: {read:?}");
    check(read == Err(Error::NoDevice), "read from a wrong address");
    accept(sent.len() - 1);
    let last = i2c.write(ADDRESS, &sent);
    accept(0);
    let first = i2c.write(ADDRESS, &sent);
    let before_read = i2c.write_read(ADDRESS, &[4], &mut one);
    accept(usize::MAX);
    println!("refused last: {last:?}, first: {first:?}, before a read: {before_read:?}");
    check(
        [last, first, before_read] == [Err(Error::Refused); 3],
        "last, first and only byte refused",
    );
    let next = i2c.write_read(ADDRESS, &[10], &mut one);
    check(
        next.is_ok() && one == sent[7..8],
        "the device answers again after that",
    );
    unwatch();
}

fn asynchronous() {
    use embedded_hal_async::i2c::I2c;
    let mut i2c = bus(Spin);
    watch(PRETEND);
    let sent = data(90);
    let mut got = [0; 50];
    let written = block_on(I2c::write(&mut i2c, ADDRESS, &sent));
    let read = block_on(I2c::write_read(&mut i2c, ADDRESS, &[4], &mut got));
    println!("write: {written:?}, read: {read:?}");
    check(
        (written, read) == (Some(Ok(())), Some(Ok(()))) && got == sent[1..],
        "the same with async",
    );

    // Dropped after 7 ms, in the middle of the data.
    let started = timer::now();
    {
        let mut future = pin!(I2c::write(&mut i2c, ADDRESS, &sent));
        let waker = waker();
        while timer::now() - started < 7_000 {
            let _ = future.as_mut().poll(&mut Context::from_waker(&waker));
        }
    }
    wait_us(100);
    let free = CLOCK.read() && DATA.read();
    // Again in full, because the device may have taken the clocks that free the bus for data.
    let sent = data(7);
    let written = block_on(I2c::write(&mut i2c, ADDRESS, &sent));
    let read = block_on(I2c::write_read(&mut i2c, ADDRESS, &[4], &mut got));
    println!("lines free: {free}, then {written:?} and {read:?}");
    check(
        free && written == Some(Ok(())) && read == Some(Ok(())) && got == sent[1..],
        "async transfer that is dropped halfway",
    );
    unwatch();
}

fn sleeping(cx: &ThreadCx) {
    let sent = data(150);
    watch(PRETEND);
    let mut i2c = bus(Spin);
    let before = OTHER_RUNS.load(Relaxed);
    let spun = i2c.write(ADDRESS, &sent);
    let while_spinning = OTHER_RUNS.load(Relaxed) - before;
    drop(i2c);

    let mut got = [0; 50];
    let mut i2c = bus(Sleep(cx));
    let before = OTHER_RUNS.load(Relaxed);
    let from = timer::now();
    let slept = i2c.write_read(ADDRESS, &[4], &mut got);
    let took = timer::now() - from;
    let while_sleeping = OTHER_RUNS.load(Relaxed) - before;
    println!("another thread counted to {while_spinning}, then to {while_sleeping} in {took} us");
    check(
        spun.is_ok() && slept.is_ok() && got == sent[1..],
        "transfer with a sleeping thread",
    );
    check(
        while_spinning == 0 && while_sleeping > 10_000,
        "another thread runs meanwhile",
    );
    unwatch();
}

fn stretching() {
    let mut byte = [0];
    let mut i2c = bus(LetGoAfter(5_000));
    watch(PRETEND);
    HOLD.store(true, Relaxed);
    let from = timer::now();
    let result = i2c.write_read(ADDRESS, &[4], &mut byte);
    let took = timer::now() - from;
    println!("clock held for 5 ms: {result:?} after {took} us");
    check(
        result.is_ok() && took > 8_000,
        "device that holds the clock for a while",
    );
    drop(i2c);

    // The controller gives up after 10 ms, and the driver waits as long again for the clock.
    let mut i2c = bus(Spin);
    HOLD.store(true, Relaxed);
    let from = timer::now();
    let result = i2c.write(ADDRESS, &[4]);
    let took = timer::now() - from;
    HELD_SINCE.store(0, Relaxed);
    CLOCK.set_pull(Pull::Up);
    wait_us(50);
    println!("clock held for too long: {result:?} after {took} us");
    check(
        result == Err(Error::ClockStuck) && (20_000..25_000).contains(&took),
        "device that holds the clock for too long",
    );
    let next = i2c.write_read(ADDRESS, &[4], &mut byte);
    check(next.is_ok(), "the bus works again after that");
    unwatch();
}
