//! What a good phone needs of its share of the packets: it pairs while the program always has news, with one, two
//! and three connections. And what happens if the controller has very few places. The phones are only bytes, as in
//! `stuck.rs`. Only for this computer.

use std::{cell::Cell, vec::Vec};

use auris::{
    bluetooth::{self, Bluetooth, Device, Event, Reason},
    embassy_futures::{
        join::{join, join3},
        select::{Either, select},
    },
    embassy_time::{Duration, Instant, Timer},
};
use trouble_host::prelude::{DefaultPacketPool, PacketPool};

use super::{
    hosts::{
        air::{Air, Controller},
        boxed,
    },
    stuck::{PAIRING, Raw, VALUES, step},
};

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Values {
    #[value(uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify)]
    short: u8,
    /// As long as a notification can be.
    #[value(uuid = "6b2f0002-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify, initial = [0; 244])]
    long: [u8; 244],
}
// Where these are in the table of the device.
const SHORT: u8 = 16;
const LONG: u8 = 19;

/// What a phone does right before it sends its key.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asks {
    Nothing,
    /// It reads this.
    For(u8),
    /// A limit for the length of messages, which the host answers by itself.
    Limit,
}

#[derive(Default)]
struct Shared {
    news: Cell<u32>,
    ended: Cell<Option<Reason>>,
}

/// The point from which all keys of the curve P-256 are calculated. So it is a good key too.
const KEY: [u8; 65] = {
    const X: u128 = 0x6B17D1F2E12C4247F8BCE6E563A440F2;
    const X2: u128 = 0x77037D812DEB33A0F4A13945D898C296;
    const Y: u128 = 0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E16;
    const Y2: u128 = 0x2BCE33576B315ECECBB6406837BF51F5;
    let mut key = [0x0C; 65];
    let parts = [X2, X, Y2, Y];
    let mut n = 0;
    while n < 64 {
        key[1 + n] = parts[n / 16].to_le_bytes()[n % 16];
        n += 1;
    }
    key
};

/// A device with so many connections. Its program always has news for a phone that has subscribed, and reads
/// what the phone does at the same time.
macro_rules! device {
    ($name:ident, $connections:literal) => {
        mod $name {
            use super::*;

            #[bluetooth::device(name = "Shares", connections = $connections)]
            struct Test {
                values: Values,
            }

            pub async fn run<T>(air: &Air, shared: &Shared, phones: impl Future<Output = T>) -> T {
                let bluetooth = Bluetooth::new(Controller { air, me: 0 });
                let work = async |device: &Device<'_, Test, Controller<'_>>| {
                    device.allow_pairing_until(Instant::MAX);
                    let values = &device.values;
                    let serve = async || {
                        loop {
                            let phone = device.advertise().await.unwrap();
                            let ended = loop {
                                let news = async {
                                    // A subscription is no event.
                                    while !phone.has_subscribed(&values.short)
                                        && !phone.has_subscribed(&values.long)
                                    {
                                        Timer::after_millis(1).await;
                                    }
                                    if phone.has_subscribed(&values.short) {
                                        phone.notify(&values.short, &1).await.is_ok()
                                    } else {
                                        phone.notify(&values.long, &[1; 244]).await.is_ok()
                                    }
                                };
                                match select(phone.next(), news).await {
                                    Either::First(Event::Disconnected(reason)) => break reason,
                                    Either::First(Event::Write(write)) => write.accept().await,
                                    Either::First(_) => {}
                                    Either::Second(true) => shared.news.update(|n| n + 1),
                                    Either::Second(false) => {}
                                }
                            };
                            shared.ended.set(Some(ended));
                        }
                    };
                    let serve = || async {
                        match $connections {
                            1 => serve().await,
                            2 => drop(join(serve(), serve()).await),
                            _ => drop(join3(serve(), serve(), serve()).await),
                        }
                    };
                    match select(serve(), phones).await {
                        Either::First(()) => unreachable!(),
                        Either::Second(done) => done,
                    }
                };
                boxed(|| Test::run(bluetooth, work)).await.unwrap()
            }
        }
    };
}
device!(one, 1);
device!(two, 2);
device!(three, 3);

fn all_is_free() {
    let all: Vec<_> = std::iter::from_fn(DefaultPacketPool::allocate).collect();
    assert_eq!(all.len(), DefaultPacketPool::capacity());
}

/// It takes everything each time that it meets the device, and waits for what the device sends back.
async fn pairs(phone: Raw<'_>, shared: &Shared, every: u64, news: Option<u8>, asks: Asks) {
    let what = format!("{every} ms, news {news:?}, asks {asks:?}");
    shared.news.set(0);
    phone.connect().await;
    assert_eq!(phone.asks(&[2, 5, 2]).await, [3, 247, 0]);
    if let Some(value) = news {
        assert_eq!(phone.asks(&[0x12, value + 1, 0, 1, 0]).await, [0x13]);
    }
    phone.holds();
    // Everything that it has got: the channel, and the first byte.
    let got = std::cell::RefCell::new(Vec::new());
    let meets = async || {
        Timer::after_millis(every).await;
        assert!(phone.side().connected.get(), "{what}");
        phone.takes(usize::MAX);
        for packet in phone.side().heard.borrow_mut().as_mut().unwrap().drain(..) {
            assert!(packet.len() <= 5 + 251);
            assert_eq!(packet.len(), 9 + usize::from(packet[5]), "in two packets");
            got.borrow_mut().push([packet[7], packet[9]]);
        }
    };
    let gets = async |channel, kind| {
        for _ in 0..4 {
            if got.borrow().contains(&[channel, kind]) {
                return;
            }
            meets().await;
        }
        panic!("{what}: no {kind} in {got:?}");
    };
    for _ in 0..3 {
        meets().await;
    }
    assert_eq!(shared.news.get() > 0, news.is_some(), "{what}");
    phone.say(PAIRING, &[1, 3, 0, 0x2D, 16, 1, 1]).await;
    gets(PAIRING, 2).await;
    let answer = match asks {
        Asks::Nothing => None,
        Asks::For(value) => {
            phone.say(VALUES, &[0x0A, value, 0]).await;
            Some(0x0B)
        }
        Asks::Limit => {
            phone.say(VALUES, &[2, 5, 2]).await;
            Some(3)
        }
    };
    phone.say(PAIRING, &KEY).await;
    // Its key and the first check.
    gets(PAIRING, 0x0C).await;
    gets(PAIRING, 3).await;
    if let Some(kind) = answer {
        gets(VALUES, kind).await;
    }
    for _ in 0..5 {
        meets().await;
    }
    // It gives up, and the news go on.
    // The simple controller drops this message for the sake of the other tests, so it goes around that.
    let failed = [2, 0x40, 0x20, 6, 0, 2, 0, PAIRING, 0, 5, 8];
    phone.air.0[0].take(failed.to_vec());
    meets().await;
    let before = shared.news.get();
    for _ in 0..5 {
        meets().await;
    }
    let more = shared.news.get() - before;
    assert_eq!(more >= 4, news.is_some(), "{what}: {more} news");
    assert_eq!(shared.ended.take(), None);
    phone.leaves().await;
    phone.is_gone().await;
    Timer::after_millis(20).await;
    assert_eq!(shared.ended.take(), Some(Reason(0x13)));
    all_is_free();
}

async fn pairs_in_all_ways(air: &Air, shared: &Shared) {
    let phone = Raw { air, me: 1 };
    for every in [1, 30, 100, 500] {
        for news in [None, Some(SHORT), Some(LONG)] {
            for asks in [Asks::Nothing, Asks::For(3), Asks::For(LONG), Asks::Limit] {
                pairs(phone, shared, every, news, asks).await;
            }
        }
    }
}

/// Phone 2 holds all places of the controller, and phone 3 comes and goes. Phone 1 has to wait for that, but stays
/// and misses nothing.
async fn few_places(air: &Air, shared: &Shared) {
    let [good, holds, visits] = [1, 2, 3].map(|me| Raw { air, me });
    good.connect().await;
    assert_eq!(good.asks(&[0x12, SHORT + 1, 0, 1, 0]).await, [0x13]);
    good.holds();
    holds.connect().await;
    holds.holds();
    let start = Instant::now();
    let done = Cell::new(false);
    let bad = async {
        for _ in 0..3 {
            // The host answers this by itself, so the last place is not kept.
            holds.say(VALUES, &[2, 23, 0]).await;
            Timer::after_millis(1).await;
        }
        holds.is_gone().await;
        let ms = start.elapsed().as_millis();
        assert!((4_000..4_020).contains(&ms), "{ms}");
        assert_eq!(shared.ended.take(), Some(Reason::STUCK));
        // The good phone goes on as if nothing had been.
        let before = shared.news.get();
        Timer::after_millis(20).await;
        assert!(shared.news.get() > before);
        done.set(true);
    };
    let come_and_go = async {
        while !done.get() {
            visits.connect().await;
            Timer::after_millis(2).await;
            visits.leaves().await;
            visits.is_gone().await;
            Timer::after_millis(2).await;
            // Its end is no news.
            if shared.ended.get() == Some(Reason(0x13)) {
                shared.ended.take();
            }
        }
    };
    let good_takes = async {
        while !done.get() {
            Timer::after_millis(1).await;
            good.takes(usize::MAX);
        }
    };
    let good_asks = async {
        let mut longest = Duration::from_ticks(0);
        while !done.get() {
            let asked = Instant::now();
            good.say(VALUES, &[0x0A, 3, 0]).await;
            let answer = good.hears(Duration::from_millis(4_100)).await;
            assert_eq!(answer, Some(b"\x0BShares".to_vec()));
            longest = longest.max(asked.elapsed());
            Timer::after_millis(1).await;
        }
        longest
    };
    let good_one = join(good_takes, good_asks);
    let ((), (), ((), longest)) = join3(bad, come_and_go, good_one).await;
    println!("  the good phone waited for {} ms", longest.as_millis());
    assert!(good.side().connected.get());
}

/// Panics if anything is not as it should be.
pub async fn run() {
    let shared = &Shared::default();
    let new = |places| {
        let air = Air::default();
        air.0[0].places.set(places);
        air
    };
    let air = &new(0);
    let phones = || pairs_in_all_ways(air, shared);
    step("pairs, 1 connection", one::run(air, shared, phones())).await;
    let air = &new(0);
    let phones = || pairs_in_all_ways(air, shared);
    step("pairs, 2 connections", two::run(air, shared, phones())).await;
    let air = &new(0);
    let phones = || pairs_in_all_ways(air, shared);
    step("pairs, 3 connections", three::run(air, shared, phones())).await;
    // Exactly what one phone needs.
    let air = &new(9);
    let phones = || pairs_in_all_ways(air, shared);
    step("pairs, 9 places", three::run(air, shared, phones())).await;
    let air = &new(3);
    let phones = || few_places(air, shared);
    step("few places", three::run(air, shared, phones())).await;
}
