//! A device named "Auris" that a phone can see, connect to and pair with.
//!
//! The phone needs an app that shows Bluetooth LE services, such as nRF Connect. Reading the only
//! value makes the phone pair, because it is only given out over an encrypted connection.
//! After subscribing to it, the phone gets the number of seconds since the start, every second.
//!
//! Counts connection time, lost connections and memory, and prints them every minute. After one
//! connection has lasted an hour, it prints "bluetooth: ok".
//!
//! **Why was a connection lost?** Reason 8 only says that nothing came from the phone for too long. These lines help
//! to find out why. `docs/lost-connections.md` has a plan for tests with a phone.
//!
//! - "timing": how often phone and device meet, and after how long a silence the connection is lost. Printed at the
//!   start and at each change. A loss right after a change, with a strong signal, points to that change. A change that
//!   the device has missed prints nothing.
//! - "signal": how strong the packets of the phone arrive, asked once in a second. -50 is strong, below -90 is weak.
//!   Weak or falling before the loss points to the distance or to something between the two. It is probably the
//!   value of the last packet that arrived, so it would stay the same during the silence itself. That was not checked
//!   on the ESP32. Lost packets have no value, so a weak connection can look better than it is.
//! - "last heard": when the phone last took a number or sent something. While it is subscribed, it takes one each
//!   second. So up to a second plus the time of the silence is normal at a loss.
//! - "longest pause of the radio": the longest time without an interrupt of the radio in each second. Much longer than
//!   usual right before a loss: the device itself may have held up the radio. As usual: its
//!   interrupts were served, but it can still have listened at the wrong time or on the wrong channel, or its
//!   controller thread was held up. What is usual while nothing arrives has to be found out with losses on purpose.
//!
//! The controller gets one short question in a second for this. The rest is only read in the memory.
//!
//! Only an example, not how a product should pair: anyone near can pair at any time.
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

mod record;

use core::{
    cell::{Cell, RefCell},
    pin::pin,
};

use auris::{
    MAX_THREADS, ThreadCx,
    bluetooth::{self, Bluetooth, Device, Error, Event, Phone, Timing, heap_use, longest_pause},
    embassy_futures::select::{Either, Either3, select, select3},
    embassy_time::{Duration, Instant, Ticker},
    info, println,
};
use record::{End, Minute, Record};

/// How long one connection has to last.
const GOAL: Duration = Duration::from_secs(3600);

#[bluetooth::device(name = "Auris")]
struct Test {
    clock: Clock,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Clock {
    /// Since the start.
    #[value(uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify, paired)]
    seconds: u32,
}

#[auris::main(priority = 10, stack = 24576)]
fn main(cx: ThreadCx) -> ! {
    let before = cx.now();
    let bluetooth = match bluetooth::start(&cx) {
        Ok(bluetooth) => bluetooth,
        Err(error) => panic!("the radio did not start: {error:?}"),
    };
    let took = (cx.now() - before).as_micros() / 1000;
    println!("the controller runs after {took} ms");
    auris::run_tasks(&cx, |spawner| spawner.spawn(test(bluetooth).unwrap()))
}

/// What the test of an hour is about.
struct Counts {
    connections: Cell<u32>,
    /// Ended by neither the phone nor us, for example because the phone was too far away.
    lost: Cell<u32>,
    paired: Cell<u32>,
    pairing_failed: Cell<u32>,
    notified: Cell<u32>,
    since: Cell<Option<Instant>>,
    /// Of the connections that have ended.
    total: Cell<Duration>,
    longest: Cell<Duration>,
    /// Of the connection now, or of the last one.
    record: RefCell<Record>,
    timing: Cell<Option<Timing>>,
    timing_changes: Cell<u32>,
    timing_since: Cell<Instant>,
}

impl Counts {
    const fn new() -> Self {
        Self {
            connections: Cell::new(0),
            lost: Cell::new(0),
            paired: Cell::new(0),
            pairing_failed: Cell::new(0),
            notified: Cell::new(0),
            since: Cell::new(None),
            total: Cell::new(Duration::MIN),
            longest: Cell::new(Duration::MIN),
            record: RefCell::new(Record::new()),
            timing: Cell::new(None),
            timing_changes: Cell::new(0),
            timing_since: Cell::new(Instant::MIN),
        }
    }

    fn connected(&self, now: Instant, timing: Timing) {
        self.since.set(Some(now));
        add_one(&self.connections);
        self.record.replace(Record::new());
        self.timing_changes.set(0);
        self.show_timing(now, timing);
        // What was before does not count.
        longest_pause();
    }

    fn show_timing(&self, now: Instant, timing: Timing) {
        self.timing.set(Some(timing));
        self.timing_since.set(now);
        let start = self.since.get().unwrap_or(now);
        println!(
            "timing after {} s: a meeting every {}.{:02} ms, latency {}, lost after {} ms of silence",
            (now - start).as_secs(),
            timing.interval.as_micros() / 1000,
            timing.interval.as_micros() % 1000 / 10,
            timing.latency,
            timing.timeout.as_millis()
        );
    }
}

fn add_one(count: &Cell<u32>) {
    count.update(|count| count + 1);
}

#[auris::task]
async fn test(bluetooth: Bluetooth) {
    let counts = Counts::new();
    // It is large, so it is built where it stays. To move it, the stack would have to hold it too.
    let work = pin!(Test::run(bluetooth, async |device| serve(device, &counts).await));
    match select(work, report(&counts)).await {
        Either::First(ended) => panic!("Bluetooth has stopped: {ended:?}"),
        Either::Second(never) => never,
    }
}

async fn serve(device: &Device<'_, Test>, counts: &Counts) -> Error {
    device.allow_pairing_until(Instant::MAX);
    loop {
        println!("a phone can now see \"Auris\"");
        let phone = match device.advertise().await {
            Ok(phone) => phone,
            Err(error) => return error,
        };
        let start = Instant::now();
        println!("connected");
        counts.connected(start, phone.timing());
        let send = send(device, &phone, counts);
        let watch = watch(&phone, counts);
        let reason = match select3(events(&phone, counts), send, watch).await {
            Either3::First(reason) => reason,
            Either3::Second(never) | Either3::Third(never) => never,
        };
        let pause = longest_pause().as_micros() / 1000;

        let lasted = start.elapsed();
        counts.since.set(None);
        counts.total.update(|total| total + lasted);
        counts.longest.update(|longest| longest.max(lasted));
        let how = if reason.is_lost() {
            add_one(&counts.lost);
            "LOST"
        } else {
            "ended"
        };
        println!(
            "the connection was {how} after {} s: {reason:?}",
            lasted.as_secs()
        );
        let end = start + lasted;
        println!(
            "  last heard {} ms before. The timing changed {} times, and was the last one for {} s",
            end.saturating_duration_since(phone.heard()).as_millis(),
            counts.timing_changes.get(),
            end.saturating_duration_since(counts.timing_since.get())
                .as_secs()
        );
        println!(
            "{}. After the last second: {pause}",
            End(&counts.record.borrow())
        );
    }
}

/// Measures once in a second, for as long as the phone is there.
async fn watch(phone: &Phone<'_>, counts: &Counts) -> ! {
    let mut ticks = Ticker::every(Duration::from_secs(1));
    loop {
        ticks.next().await;
        // Its event can get lost while the program is busy.
        if counts.timing.get() != Some(phone.timing()) {
            changed(phone.timing(), counts);
        }
        let signal = phone.signal().await;
        let pause = longest_pause().as_micros() / 1000;
        counts.record.borrow_mut().add(signal, pause);
    }
}

fn changed(timing: Timing, counts: &Counts) {
    add_one(&counts.timing_changes);
    counts.show_timing(Instant::now(), timing);
}

/// Returns when the connection has ended.
async fn events(phone: &Phone<'_>, counts: &Counts) -> bluetooth::Reason {
    loop {
        match phone.next().await {
            Event::Disconnected(reason) => return reason,
            Event::Paired => {
                add_one(&counts.paired);
                println!("paired. A number can have {} bytes", phone.longest());
            }
            Event::PairingFailed => {
                add_one(&counts.pairing_failed);
                println!("pairing failed");
            }
            Event::Timing(timing) => changed(timing, counts),
            _ => {}
        }
    }
}

async fn send(device: &Device<'_, Test>, phone: &Phone<'_>, counts: &Counts) -> ! {
    let mut ticks = Ticker::every(Duration::from_secs(1));
    loop {
        ticks.next().await;
        let now = Instant::now().as_secs() as u32;
        // Only to a phone that has subscribed.
        match phone.notify(&device.clock.seconds, &now).await {
            Ok(true) => add_one(&counts.notified),
            Ok(false) => {}
            Err(error) => println!("not sent: {error:?}"),
        }
    }
}

/// Prints every minute, and once when a connection has lasted long enough.
async fn report(counts: &Counts) -> ! {
    let mut seconds = Ticker::every(Duration::from_secs(1));
    let mut reached = false;
    let mut second = 0_u32;
    loop {
        seconds.next().await;
        second += 1;
        let now = counts.since.get().map_or(Duration::MIN, |s| s.elapsed());
        let done = !reached && now >= GOAL;
        if second.is_multiple_of(60) || done {
            print(counts, now);
        }
        if done {
            reached = true;
            println!(
                "bluetooth: ok, one connection has lasted {} s",
                now.as_secs()
            );
        }
    }
}

fn print(counts: &Counts, now: Duration) {
    println!(
        "after {} s: connected for {} s, longest {} s, all {} s",
        Instant::now().as_secs(),
        now.as_secs(),
        now.max(counts.longest.get()).as_secs(),
        (counts.total.get() + now).as_secs()
    );
    println!(
        "  connections {}, lost {}, paired {}, pairing failed {}, numbers sent {}",
        counts.connections.get(),
        counts.lost.get(),
        counts.paired.get(),
        counts.pairing_failed.get(),
        counts.notified.get()
    );
    if counts.since.get().is_some() {
        println!("{}", Minute(&counts.record.borrow()));
    }
    println!("  radio heap: {:?}", heap_use());
    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "  stack of {}: {} of {}",
            thread.name, thread.stack_used, thread.stack_size
        );
    }
}
