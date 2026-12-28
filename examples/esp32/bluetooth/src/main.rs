//! A device named "Auris" that a phone can see, connect to and pair with.
//!
//! The phone needs an app that shows Bluetooth LE services, such as nRF Connect. Reading the only
//! value makes the phone pair, because it is only given out over an encrypted connection.
//! After subscribing to it, the phone gets the number of seconds since the start, every second.
//!
//! Counts connection time, lost connections and memory, and prints them every minute. After one
//! connection has lasted an hour, it prints "bluetooth: ok".
//!
//! Only an example, not how a product should pair: anyone near can pair at any time.
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::{cell::Cell, pin::pin};

use auris::{
    MAX_THREADS, ThreadCx,
    bluetooth::{self, Bluetooth, Device, Error, Event, Phone, heap_use},
    embassy_futures::select::{Either, select},
    embassy_time::{Duration, Instant, Ticker},
    info, println,
};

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
#[derive(Default)]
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
}

fn add_one(count: &Cell<u32>) {
    count.update(|count| count + 1);
}

#[auris::task]
async fn test(bluetooth: Bluetooth) {
    let counts = Counts::default();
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
        counts.since.set(Some(start));
        add_one(&counts.connections);
        println!("connected");
        let send = send(device, &phone, counts);
        let Either::First(reason) = select(events(&phone, counts), send).await;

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
    }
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
    println!("  radio heap: {:?}", heap_use());
    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "  stack of {}: {} of {}",
            thread.name, thread.stack_used, thread.stack_size
        );
    }
}
