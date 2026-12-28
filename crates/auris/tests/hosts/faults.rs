//! What a phone can do to a device by mistake or on purpose, and what a slow program can do to itself.
//! Only for this computer.

use std::{future::poll_fn, task::Poll};

use auris::{
    bluetooth::{self, Bluetooth, Device, Event, Link, Phone, Reason},
    embassy_futures::{
        join::join,
        select::{Either, select},
    },
    embassy_time::{Duration, Instant, Timer, with_timeout},
};

use super::hosts::{
    PhoneStack,
    air::{Air, Controller, Side},
    boxed, connect, end, pair, with_host,
};

#[bluetooth::device(name = "Faults", connections = 2)]
struct Faults {
    battery: Battery,
}

/// With short UUIDs, because a phone can only search for the values of those.
#[bluetooth::service(uuid = 0x180F)]
struct Battery {
    #[value(uuid = 0x2A19, read, paired, initial = 42)]
    secret: u8,
    #[value(uuid = 0x2A1A, read, notify, initial = 7)]
    open: u8,
}

type FaultsDevice<'d, 'a> = Device<'d, Faults, Controller<'a>>;

/// Sends a message about values as phone 1, below its host.
async fn send(air: &Air, message: &[u8]) {
    let length = message.len() as u8;
    let packet = [&[2, 0x40, 0, length + 4, 0, length, 0, 4, 0], message].concat();
    let phone = Controller { air, me: 1 };
    let sent = poll_fn(|cx| phone.poll_send(cx, &packet)).await;
    assert_eq!(sent, Ok(()));
}

/// The same, and gives what the device answers.
pub async fn say(air: &Air, message: &[u8]) -> Vec<u8> {
    air.0[1].heard.replace(Some(Vec::new()));
    send(air, message).await;
    Timer::after_millis(5).await;
    let heard = air.0[1].heard.take().unwrap();
    // Without the notifications.
    let mut answers = heard.iter().map(|p| &p[9..]).filter(|m| m[0] != 0x1B);
    let answer = answers.next().unwrap_or_default().into();
    assert_eq!(answers.next(), None);
    answer
}

/// Says whether the phone was sent anything.
async fn notify_until_gone(device: &FaultsDevice<'_, '_>, phone: &Phone<'_>) -> bool {
    let mut sent = false;
    loop {
        let next = select(phone.next(), Timer::after_millis(2)).await;
        if matches!(next, Either::First(Event::Disconnected(_))) {
            return sent;
        }
        sent |= phone
            .notify(&device.battery.open, &1)
            .await
            .unwrap_or(false);
    }
}

/// The device, one step after the other. The phone does the same steps.
async fn device_steps(device: &FaultsDevice<'_, '_>, air: &Air) {
    let open = &device.battery.open;
    let disconnected = |event| match event {
        Event::Disconnected(reason) => Some(reason),
        _ => None,
    };
    let is_gone = |phone: &Side| !phone.connected.get();

    // 1. Bad messages.
    let phone = device.advertise().await.unwrap();
    loop {
        assert_eq!(phone.longest(), 20);
        if let Some(reason) = disconnected(phone.next().await) {
            assert_eq!(reason, Reason(0x13));
            break;
        }
    }
    drop(phone);

    // 2. Slow: pairing fills the queue of the host, so the end has no room.
    device.allow_pairing_until(Instant::MAX);
    let phone = device.advertise().await.unwrap();
    while !is_gone(&air.0[1]) {
        Timer::after_millis(10).await;
    }
    assert!(matches!(phone.next().await, Event::Paired));
    for _ in 0..2 {
        let end = with_timeout(Duration::from_secs(1), phone.next()).await;
        assert_eq!(disconnected(end.unwrap()), Some(Reason::UNKNOWN));
    }
    assert!(!Reason::UNKNOWN.is_lost());
    drop(phone);

    // 3. The phone subscribes, goes, and comes back while its older `Phone` is still here.
    let old = device.advertise().await.unwrap();
    assert!(notify_until_gone(device, &old).await);
    let again = select(device.advertise(), Timer::after_millis(50)).await;
    assert!(matches!(again, Either::Second(())), "two of the same phone");
    drop(old);
    let phone = device.advertise().await.unwrap();
    // It has not subscribed on this connection.
    assert!(!phone.notify(open, &2).await.unwrap());
    assert!(notify_until_gone(device, &phone).await);
    drop(phone);

    // 4. Gives up at the moment in which the phone connects.
    // Everything is in one task here, so this gets its turn whenever anything happens.
    let connected = poll_fn(|_| {
        if is_gone(&air.0[1]) {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    });
    let first = select(connected, device.advertise()).await;
    assert!(matches!(first, Either::First(())));
    Timer::after_millis(50).await;
    assert!(is_gone(&air.0[1]), "connected, and nobody serves it");
    // And everything still works.
    let phone = device.advertise().await.unwrap();
    while disconnected(phone.next().await).is_none() {}
    drop(phone);

    // 5. Every kind of message.
    let phone = device.advertise().await.unwrap();
    while disconnected(phone.next().await).is_none() {}
}

async fn phone_steps(air: &Air, stack: &PhoneStack<'_, '_>) {
    // 1. Nobody has paired. A wrong guess and the right one get the same answer.
    let phone = connect(stack).await;
    let not_found = [1, 6, 0, 0, 0x0A];
    for guess in 41..=43 {
        let find = [6, 1, 0, 0xFF, 0xFF, 0x19, 0x2A, guess];
        assert_eq!(say(air, &find).await, not_found);
    }
    let refused = say(air, &[8, 1, 0, 0xFF, 0xFF, 0x19, 0x2A]).await;
    assert_eq!((refused[0], refused[4]), (1, 5));
    // Services can still be found that way.
    let find = [6, 1, 0, 0xFF, 0xFF, 0, 0x28, 0x0F, 0x18];
    assert_eq!(say(air, &find).await[0], 7);
    for limit in [0, 1, 3, 22] {
        assert_eq!(say(air, &[2, limit, 0]).await, [3, 23, 0]);
        // An answer to a question that the device has not asked.
        assert_eq!(say(air, &[3, limit, 0]).await, []);
    }
    let too_short: [&[u8]; 7] = [&[], &[2], &[6, 1], &[8, 1, 0], &[0x0A], &[0x12, 1], &[0x52]];
    // An error without its last byte, a question for several values without a whole one, and one for groups
    // with a long UUID.
    let error = [1, 0x0A, 3, 0];
    let groups = [&[0x10, 1, 0, 0xFF, 0xFF][..], &[7; 16]].concat();
    let others: [&[u8]; 4] = [&error, &[0x20], &[0x20, 3], &groups];
    for message in too_short.into_iter().chain(others) {
        assert_eq!(say(air, message).await, []);
    }
    phone.disconnect();
    end(&phone).await;
    drop(phone);

    // 2.
    let phone = connect(stack).await;
    assert!(pair(&phone).await);
    Timer::after_millis(20).await;
    phone.disconnect();
    end(&phone).await;
    drop(phone);

    // 3. Finds where to subscribe, and does it.
    let subscribe = async || {
        // The first place is that of Service Changed.
        let found = say(air, &[8, 1, 0, 0xFF, 0xFF, 0x02, 0x29]).await;
        assert_eq!((&found[..2], found.len()), (&[9, 4][..], 2 + 2 * 4));
        assert_eq!(say(air, &[0x12, found[6], 0, 1, 0]).await, [0x13]);
        Timer::after_millis(10).await;
    };
    let phone = connect(stack).await;
    subscribe().await;
    phone.disconnect();
    end(&phone).await;
    drop(phone);
    let mut turned_away = 0;
    let phone = loop {
        let phone = connect(stack).await;
        if with_timeout(Duration::from_millis(20), end(&phone))
            .await
            .is_err()
        {
            break phone;
        }
        turned_away += 1;
        // Here, a new try takes no time at all by itself.
        Timer::after_millis(5).await;
    };
    assert!(turned_away > 0);
    subscribe().await;
    phone.disconnect();
    end(&phone).await;
    drop(phone);

    // 4.
    let phone = connect(stack).await;
    end(&phone).await;
    drop(phone);
    let phone = connect(stack).await;
    phone.disconnect();
    end(&phone).await;
    drop(phone);

    // 5. Each kind that there can be, in each length up to the usual limit and in some above it. A new version
    // of the host may read other kinds, or read them in another way.
    let phone = connect(stack).await;
    air.0[1].deaf.set(true);
    let every_handle = [1, 0, 0xFF, 0xFF, 0, 0x28];
    let fills: [&[u8]; 4] = [&[0], &[1, 0], &[0xFF], &every_handle];
    for kind in 0..=0xFF {
        for fill in fills {
            for length in (0..=23).chain([64, 246]) {
                let rest = fill.iter().copied().cycle().take(length);
                let message: Vec<u8> = [kind].into_iter().chain(rest).collect();
                send(air, &message).await;
                Timer::after_micros(20).await;
            }
        }
        // The device still answers.
        let answer = say(air, &[0x0A, 0xFF, 0xFF]).await;
        assert_eq!(answer, [1, 0x0A, 0xFF, 0xFF, 1], "{kind:#04x}");
    }
    phone.disconnect();
    end(&phone).await;
}

pub async fn run() {
    let air = Air::default();
    let bluetooth = Bluetooth::new(Controller { air: &air, me: 0 });
    let work = async |device: &FaultsDevice<'_, '_>| {
        let phone = with_host(&air, 1, async |stack| phone_steps(&air, stack).await);
        join(device_steps(device, &air), phone).await;
    };
    boxed(|| Faults::run(bluetooth, work)).await.unwrap();
}
