//! What a program can measure about its connections: how strong the signal is, when phone and device meet, and when
//! the phone was last heard. The device has the real Bluetooth host, and the phones are only bytes, as in
//! `stuck.rs`. Only for this computer.

use std::{cell::Cell, vec::Vec};

use auris::{
    bluetooth::{self, Bluetooth, Device, Event, Phone, Reason, Timing},
    embassy_futures::{
        join::join,
        poll_once,
        select::{Either, select},
    },
    embassy_time::{Duration, Instant, Timer},
};

use super::{
    hosts::{
        air::{Air, Controller, address},
        boxed,
    },
    stuck::{Raw, VALUES},
};

#[bluetooth::device(name = "Lost", connections = 2)]
struct Test {
    values: Values,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Values {
    #[value(uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify)]
    number: u8,
}
const NUMBER: u8 = 16;

type TestDevice<'d, 'a> = Device<'d, Test, Controller<'a>>;

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// What the simulated controller says about a new connection.
const FIRST: Timing = Timing {
    interval: ms(30),
    latency: 0,
    timeout: ms(4000),
};

/// Phone `me` connects to a device that shows itself.
async fn meet<'d>(device: &TestDevice<'d, '_>, air: &Air, me: usize) -> Phone<'d> {
    let raw = Raw { air, me };
    let (phone, ()) = join(device.advertise(), raw.connect()).await;
    phone.unwrap()
}

/// The controller says that the connection with the first phone has another timing.
fn new_timing(air: &Air, interval: u8, latency: u8, timeout: u8) {
    air.0[0].event(&[
        4, 0x3E, 10, 3, 0, 0x40, 0, interval, 0, latency, 0, timeout, 0,
    ]);
}

/// The phone was heard about then, in milliseconds before now.
fn heard(phone: &Phone<'_>, before: u64) {
    let since = phone.heard().elapsed();
    assert!(since >= ms(before) && since < ms(before + 5), "{since:?}");
}

/// The next event, while the program does nothing else.
async fn next<'d>(phone: &Phone<'d>) -> Event<'d> {
    let next = select(phone.next(), Timer::after_secs(10)).await;
    let Either::First(event) = next else {
        panic!("nothing happens");
    };
    event
}

/// Reads for so long, and nothing happens that the program has to know.
async fn quiet(phone: &Phone<'_>, time: Duration) {
    let next = select(phone.next(), Timer::after(time)).await;
    assert!(matches!(next, Either::Second(())));
}

async fn timing(device: &TestDevice<'_, '_>, air: &Air) {
    let phone = meet(device, air, 1).await;
    assert_eq!(phone.timing(), FIRST);
    new_timing(air, 12, 1, 72);
    let second = Timing {
        interval: ms(15),
        latency: 1,
        timeout: ms(720),
    };
    assert!(matches!(next(&phone).await, Event::Timing(timing) if timing == second));
    assert_eq!(phone.timing(), second);

    // The program is busy, so events get lost. The timing is still right.
    for interval in 13..=24 {
        new_timing(air, interval, 0, 200);
    }
    Timer::after_millis(5).await;
    let last = Timing {
        interval: ms(30),
        latency: 0,
        timeout: ms(2000),
    };
    assert_eq!(phone.timing(), last);
    let mut events = 0;
    while let Either::First(Event::Timing(_)) = select(phone.next(), Timer::after_millis(5)).await {
        events += 1;
    }
    assert!((1..12).contains(&events), "{events}");

    Raw { air, me: 1 }.breaks_off();
    assert!(matches!(next(&phone).await, Event::Disconnected(Reason(8))));
    assert_eq!(phone.timing(), last, "it stays after the end");
}

/// The phone is heard when it says something and when it takes something, and by nothing else.
async fn last_heard(device: &TestDevice<'_, '_>, air: &Air) {
    let raw = Raw { air, me: 1 };
    let phone = meet(device, air, 1).await;
    heard(&phone, 0);
    quiet(&phone, ms(300)).await;
    heard(&phone, 300);
    raw.say(VALUES, &[0x12, NUMBER + 1, 0, 1, 0]).await;
    quiet(&phone, ms(100)).await;
    heard(&phone, 100);
    assert!(phone.has_subscribed(&device.values.number));

    // The answer to a question about the signal, and another timing, come from the controller alone.
    phone.signal().await;
    new_timing(air, 12, 0, 72);
    assert!(matches!(next(&phone).await, Event::Timing(_)));
    heard(&phone, 100);

    raw.holds();
    assert!(phone.notify(&device.values.number, &1).await.unwrap());
    quiet(&phone, ms(500)).await;
    heard(&phone, 600);
    assert_eq!(raw.takes(1), 1);
    quiet(&phone, ms(50)).await;
    heard(&phone, 50);

    quiet(&phone, ms(700)).await;
    raw.breaks_off();
    assert!(matches!(next(&phone).await, Event::Disconnected(Reason(8))));
    heard(&phone, 750);

    // Another phone gets the same number while the program still has the first one.
    let connected = [
        &[4, 0x3E, 19, 1, 0, 0x40, 0, 1, 0][..],
        &address(3),
        &[24, 0, 0, 0, 144, 1, 0],
    ];
    let third = async {
        Timer::after_millis(200).await;
        air.0[0].event(&connected.concat());
    };
    let (other, ()) = join(device.advertise(), third).await;
    let other = other.unwrap();
    raw.side().connected.set(true);
    raw.say(VALUES, &[0x0A, 3, 0]).await;
    quiet(&other, ms(20)).await;
    heard(&other, 20);
    let since = phone.heard().elapsed();
    assert!(
        since > ms(960),
        "the first one was not heard again: {since:?}"
    );
    assert_eq!(phone.signal().await, None);
    raw.breaks_off();
    assert!(matches!(next(&other).await, Event::Disconnected(Reason(8))));
}

async fn signals(device: &TestDevice<'_, '_>, air: &Air) {
    let asked = || air.0[0].signals_asked.get();
    let before = asked();
    let (first, second) = (meet(device, air, 1).await, meet(device, air, 2).await);
    quiet(&first, ms(5000)).await;
    assert_eq!(asked(), before, "nobody asks by itself");

    air.0[1].signal.set(-70);
    air.0[2].signal.set(-91);
    assert_eq!(first.signal().await, Some(-70));
    assert_eq!(second.signal().await, Some(-91));
    let both = join(second.signal(), first.signal()).await;
    assert_eq!(both, (Some(-91), Some(-70)));
    for unknown in [0, 127] {
        air.0[1].signal.set(unknown);
        assert_eq!(first.signal().await, None);
    }
    assert_eq!(asked(), before + 6);

    // The program gives up a question at any time. The next answer is the right one, and the host goes on.
    air.0[1].signal.set(-60);
    air.0[0].signal_waits.replace(Some(Vec::new()));
    let given_up = select(first.signal(), Timer::after_millis(10)).await;
    assert!(matches!(given_up, Either::Second(())));
    assert!(poll_once(first.signal()).is_pending());
    let answers = async {
        Timer::after_millis(10).await;
        let waits = air.0[0].signal_waits.take().unwrap();
        assert_eq!(waits, [0x40], "one question at a time");
        Controller { air, me: 0 }.tell_signal(0x40);
    };
    assert_eq!(join(second.signal(), answers).await.0, Some(-91));
    assert_eq!(first.signal().await, Some(-60));

    // The phone goes while the controller thinks, and the answer is about another one that has got its number.
    air.0[0].signal_waits.replace(Some(Vec::new()));
    let goes = async {
        Timer::after_millis(10).await;
        Raw { air, me: 1 }.breaks_off();
        Timer::after_millis(10).await;
        assert_eq!(air.0[0].signal_waits.take().unwrap(), [0x40]);
        air.0[1].connected.set(true);
        Controller { air, me: 0 }.tell_signal(0x40);
        air.0[1].connected.set(false);
    };
    assert_eq!(join(first.signal(), goes).await.0, None);
    assert!(matches!(next(&first).await, Event::Disconnected(Reason(8))));
    let count = asked();
    assert_eq!(first.signal().await, None);
    assert_eq!(
        asked(),
        count,
        "the controller does not know this phone any more"
    );
    assert_eq!(second.signal().await, Some(-91));

    // Questions do not stop what the host does: this phone connects again, while the program asks about the other.
    drop(first);
    let done = Cell::new(false);
    let asks = async {
        while !done.get() {
            assert_eq!(second.signal().await, Some(-91));
        }
    };
    let comes = async {
        let phone = meet(device, air, 1).await;
        assert_eq!(phone.timing(), FIRST);
        done.set(true);
        phone
    };
    let ((), first) = join(asks, comes).await;
    for (phone, me) in [(first, 1), (second, 2)] {
        Raw { air, me }.leaves().await;
        assert!(matches!(
            next(&phone).await,
            Event::Disconnected(Reason(0x13))
        ));
    }
}

/// An hour as the `bluetooth` example measures it: one question and one number in each second. Then a loss.
async fn an_hour(device: &TestDevice<'_, '_>, air: &Air) {
    let raw = Raw { air, me: 1 };
    let phone = meet(device, air, 1).await;
    raw.say(VALUES, &[0x12, NUMBER + 1, 0, 1, 0]).await;
    let before = air.0[0].signals_asked.get();
    let start = Instant::now();
    for second in 1..=3600_u64 {
        let until = start + Duration::from_secs(second);
        let wait = select(phone.next(), Timer::at(until)).await;
        assert!(matches!(wait, Either::Second(())));
        let signal = -50 - (second % 40) as i8;
        raw.side().signal.set(signal);
        assert!(phone.notify(&device.values.number, &1).await.unwrap());
        assert_eq!(phone.signal().await, Some(signal));
        assert!(phone.heard().elapsed() < ms(1005));
    }
    assert_eq!(air.0[0].signals_asked.get() - before, 3600);
    quiet(&phone, ms(720)).await;
    raw.breaks_off();
    assert!(matches!(next(&phone).await, Event::Disconnected(Reason(8))));
    heard(&phone, 720);
}

/// Panics if anything is not as it should be.
pub async fn run() {
    let air = Air::default();
    let bluetooth = Bluetooth::new(Controller { air: &air, me: 0 });
    let work = async |device: &TestDevice<'_, '_>| {
        boxed(|| timing(device, &air)).await;
        boxed(|| last_heard(device, &air)).await;
        boxed(|| signals(device, &air)).await;
        boxed(|| an_hour(device, &air)).await;
    };
    boxed(|| Test::run(bluetooth, work)).await.unwrap();
}
