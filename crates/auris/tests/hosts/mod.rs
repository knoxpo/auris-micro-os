//! The real Bluetooth host, three times: once as the device, written as a program would write it, and
//! twice as a phone. Below them are the simple controllers in `air.rs`.
//!
//! Runs on this computer in `bluetooth.rs`, and on the chip in the `async-test` example.

extern crate alloc;

pub mod air;

use alloc::boxed::Box;
use core::{cell::Cell, pin::Pin};

use air::{Air, Controller, address};
use auris::{
    bluetooth::{self, Bluetooth, Device, Error, Event, Phone, Reason},
    embassy_futures::{
        join::join,
        select::{Either, select, select3},
    },
    embassy_time::{Duration, Instant, Timer},
};
use auris_bluetooth::{BUFFERS, Hci};
use heapless::Vec;
use trouble_host::prelude::*;

// The device.

#[bluetooth::device(name = "A name that has all 29 bytes.", connections = 2)]
struct Test {
    values: Values,
    /// From the Bluetooth standard.
    battery: Battery,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Values {
    #[value(
        uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20",
        read,
        notify,
        paired,
        initial = 42
    )]
    secret: u8,
    #[value(uuid = "6b2f0002-7f0a-4c39-9d3c-1f6a3d1c5e20", write_without_response)]
    sink: u8,
    /// For how many milliseconds phones can pair from now on. The device refuses more than 1000.
    #[value(uuid = "6b2f0003-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write)]
    pairing: u16,
    #[value(uuid = "6b2f0004-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write, notify)]
    text: Vec<u8, 60>,
    /// One byte more than a notification can have.
    #[value(uuid = "6b2f0005-7f0a-4c39-9d3c-1f6a3d1c5e20", notify, initial = [0; 245])]
    too_long: [u8; 245],
}

#[bluetooth::service(uuid = 0x180F)]
struct Battery {
    #[value(uuid = 0x2A19, read, initial = 99)]
    level: u8,
}

const WRITES: u8 = 100;

/// What the device has seen.
#[derive(Default)]
struct Seen {
    connections: Cell<u32>,
    most_at_once: Cell<u32>,
    now: Cell<u32>,
    paired: Cell<u32>,
    pairing_failed: Cell<u32>,
    writes: Cell<u32>,
}

type TestDevice<'d, 'a> = Device<'d, Test, Controller<'a>>;

/// Serves one phone after the other. Two of it run at once.
async fn serve(device: &TestDevice<'_, '_>, seen: &Seen) {
    loop {
        let phone = device.advertise().await.unwrap();
        seen.connections.update(|n| n + 1);
        seen.now.update(|n| n + 1);
        seen.most_at_once.update(|n| n.max(seen.now.get()));
        let reason = one_phone(device, seen, &phone).await;
        assert_eq!(reason, Reason(0x13));
        assert!(!reason.is_lost() && Reason(0x08).is_lost());
        // It says that it is gone, and not that it was sent.
        let gone = phone.notify(&device.values.text, &Vec::new()).await;
        assert!(!matches!(gone, Ok(true)), "{gone:?}");
        seen.now.update(|n| n - 1);
    }
}

async fn one_phone(device: &TestDevice<'_, '_>, seen: &Seen, phone: &Phone<'_>) -> Reason {
    let values = &device.values;
    let mut last = 0;
    loop {
        // Gives up now and then, as a program with other work would.
        let event = match select(phone.next(), Timer::after_micros(700)).await {
            Either::First(event) => event,
            Either::Second(()) => continue,
        };
        match event {
            Event::Disconnected(reason) => return reason,
            Event::Paired => {
                seen.paired.update(|n| n + 1);
                // The phone has not subscribed yet.
                let sent = phone.notify(&values.secret, &0).await;
                assert!(matches!(sent, Ok(false)), "{sent:?}");
                device.set(&values.secret, &(100 + seen.paired.get() as u8));
            }
            Event::PairingFailed => seen.pairing_failed.update(|n| n + 1),
            Event::Write(write) => {
                if let Some(n) = write.get(&values.sink) {
                    assert_eq!(n, last + 1, "a write is lost");
                    last = n;
                    seen.writes.update(|n| n + 1);
                    // Without `accept`, which does the same.
                    drop(write);
                } else if let Some(time) = write.get(&values.pairing) {
                    if time > 1000 {
                        write.refuse().await;
                        continue;
                    }
                    device.allow_pairing_until(Instant::now() + Duration::from_millis(time.into()));
                    write.accept().await;
                } else if let Some(text) = write.get(&values.text) {
                    write.accept().await;
                    // Says the same back, but backwards.
                    let back: Vec<u8, 60> = text.iter().rev().copied().collect();
                    assert!(phone.notify(&values.text, &back).await.unwrap());
                    assert_eq!(phone.longest(), 244);
                    let sent = phone.notify(&values.too_long, &[0; 245]).await;
                    assert!(matches!(sent, Err(Error::TooLong)), "{sent:?}");
                } else {
                    panic!("a write to nothing");
                }
            }
            _ => {}
        }
    }
}

// The phones.

pub type PhoneController<'a> = ExternalController<&'a Hci<Controller<'a>>, 1>;
pub type Client<'s, 'a> = GattClient<'s, PhoneController<'a>, DefaultPacketPool, 10>;

pub type PhoneStack<'s, 'a> = Stack<'s, PhoneController<'a>, DefaultPacketPool>;

/// Runs the host of phone `me` for as long as `work` takes.
pub async fn with_host(air: &Air, me: usize, work: impl AsyncFnOnce(&PhoneStack<'_, '_>)) {
    let hci = Hci::new(Controller { air, me });
    hci.allow_pairing_until(Instant::MAX);
    let mut resources: HostResources<_, DefaultPacketPool, 1, 0> = HostResources::new();
    let stack = trouble_host::new(PhoneController::new(&hci), &mut resources).build();
    let mut runner = stack.runner();
    let Either::Second(()) = select(runner.run(), work(&stack)).await else {
        panic!("the phone's host has stopped");
    };
}

pub async fn connect<'s>(stack: &'s PhoneStack<'_, '_>) -> Connection<'s, DefaultPacketPool> {
    let config = ConnectConfig {
        connect_params: Default::default(),
        scan_config: ScanConfig {
            filter_accept_list: &[Address::new(AddrKind::PUBLIC, BdAddr::new(address(0)))],
            ..Default::default()
        },
    };
    stack.central().connect(&config).await.unwrap()
}

pub async fn end(connection: &Connection<'_, DefaultPacketPool>) {
    while !matches!(
        connection.next().await,
        ConnectionEvent::Disconnected { .. }
    ) {}
}

/// Connects as phone `me`, runs `work`, and disconnects.
pub async fn with_client(
    air: &Air,
    me: usize,
    times: u32,
    work: impl AsyncFn(&Client<'_, '_>, &Connection<'_, DefaultPacketPool>),
) {
    let all = async |stack: &PhoneStack<'_, '_>| {
        for _ in 0..times {
            let connection = connect(stack).await;
            let client = Client::new(stack, &connection).await.unwrap();
            let work = work(&client, &connection);
            let Either::Second(()) = select(client.task(), work).await else {
                panic!("the client has stopped");
            };
            connection.disconnect();
            end(&connection).await;
        }
    };
    with_host(air, me, all).await;
}

fn uuid(n: u128) -> Uuid {
    let uuid = 0x6b2f0000_7f0a_4c39_9d3c_1f6a3d1c5e20_u128 + (n << 96);
    Uuid::new_long(uuid.to_le_bytes())
}

/// The error in an answer to the phone.
pub fn refused<T>(
    result: Result<T, BleHostError<auris_bluetooth::Error>>,
    code: AttErrorCode,
) -> bool {
    matches!(result, Err(BleHostError::BleHost(trouble_host::Error::Att(e))) if e == code)
}

/// Asks to pair, and says whether that worked.
pub async fn pair(connection: &Connection<'_, DefaultPacketPool>) -> bool {
    connection.request_security().unwrap();
    loop {
        match connection.next().await {
            ConnectionEvent::PairingComplete { bond, .. } => {
                assert!(bond.is_none(), "nobody keeps the key");
                return true;
            }
            ConnectionEvent::PairingFailed(_) => return false,
            _ => {}
        }
    }
}

async fn first_phone(air: &Air) {
    let turn = Cell::new(0);
    with_client(air, 1, 2, async |client, connection| {
        let services = client.services_by_uuid(&uuid(0)).await.unwrap();
        let find = async |n| -> Characteristic<[u8]> {
            let found = client.characteristic_by_uuid(&services[0], &uuid(n)).await;
            found.unwrap()
        };
        let (secret, sink) = (find(1).await, find(2).await);
        let (pairing, text) = (find(3).await, find(4).await);
        let mut value = [0; 60];
        let read = async |from, to: &mut [u8]| client.read_characteristic(from, to).await;

        // The time for pairing of the connection before is over, or there was none yet.
        let not_paired = AttErrorCode::INSUFFICIENT_AUTHENTICATION;
        assert!(refused(read(&secret, &mut value).await, not_paired));
        let subscribe = client.subscribe(&secret, false).await;
        assert!(refused(subscribe, not_paired));
        assert!(!pair(connection).await);
        assert!(!pair(connection).await, "and once more");
        assert!(refused(read(&secret, &mut value).await, not_paired));

        // Too short, too much, and then a time that the device takes.
        let write = client.write_characteristic(&pairing, &[1]).await;
        assert!(refused(write, AttErrorCode::INVALID_ATTRIBUTE_VALUE_LENGTH));
        assert_eq!(read(&pairing, &mut value).await.unwrap(), 2);
        let old = [value[0], value[1]];
        let too_long = 1001_u16.to_le_bytes();
        let write = client.write_characteristic(&pairing, &too_long).await;
        assert!(refused(write, AttErrorCode::VALUE_NOT_ALLOWED));
        read(&pairing, &mut value).await.unwrap();
        assert_eq!(value[..2], old);
        let time = 1000_u16.to_le_bytes();
        client.write_characteristic(&pairing, &time).await.unwrap();
        read(&pairing, &mut value).await.unwrap();
        assert_eq!(value[..2], time);
        assert!(pair(connection).await);
        turn.update(|n| n + 1);
        read(&secret, &mut value).await.unwrap();
        assert_eq!(value[0], 100 + turn.get());
        client.subscribe(&secret, false).await.unwrap();

        // The device says it backwards.
        let mut heard = client.subscribe(&text, false).await.unwrap();
        for length in [60, 1] {
            let long: Vec<u8, 60> = (0..length).collect();
            client.write_characteristic(&text, &long).await.unwrap();
            let said = heard.next().await;
            assert!(said.as_ref().iter().copied().eq((0..length).rev()));
        }

        // Many packets for a device that does not read them for a while.
        let device = &air.0[0];
        device.slow.set(true);
        for n in 1..=WRITES {
            client
                .write_characteristic_without_response(&sink, &[n])
                .await
                .unwrap();
        }
        let slow_wakes = async {
            loop {
                Timer::after_millis(1).await;
                device.wake();
            }
        };
        let wait = async {
            Timer::after_millis(100).await;
            device.slow.set(false);
            device.wake();
            Timer::after_millis(100).await;
        };
        select(slow_wakes, wait).await;
        assert_eq!(device.most_unread.get(), BUFFERS.into());

        // The time for pairing ends before the next connection.
        client
            .write_characteristic(&pairing, &[0, 0])
            .await
            .unwrap();
    })
    .await;
}

/// Comes while the first one is connected, and does not pair.
async fn second_phone(air: &Air) {
    while !air.0[1].connected.get() {
        Timer::after_millis(1).await;
    }
    with_client(air, 2, 1, async |client, _| {
        let services = client.services_by_uuid(&uuid(0)).await.unwrap();
        let found = client.characteristic_by_uuid(&services[0], &uuid(4)).await;
        let text: Characteristic<[u8]> = found.unwrap();
        let mut heard = client.subscribe(&text, false).await.unwrap();
        client.write_characteristic(&text, b"abc").await.unwrap();
        assert_eq!(heard.next().await.as_ref(), b"cba");
        let mut value = [0; 60];
        let length = client.read_characteristic(&text, &mut value).await.unwrap();
        assert_eq!(&value[..length], b"cba");

        let battery = Uuid::new_short(0x180F);
        let services = client.services_by_uuid(&battery).await.unwrap();
        let level = Uuid::new_short(0x2A19);
        let level: Characteristic<[u8]> = client
            .characteristic_by_uuid(&services[0], &level)
            .await
            .unwrap();
        client
            .read_characteristic(&level, &mut value)
            .await
            .unwrap();
        assert_eq!(value[0], 99);
        let write = client.write_characteristic(&level, &[1]).await;
        assert!(refused(write, AttErrorCode::WRITE_NOT_PERMITTED));
    })
    .await;
}

/// The hosts are large. This way, not all of them are on the stack at once.
#[inline(never)]
pub fn boxed<F: Future>(make: impl FnOnce() -> F) -> Pin<Box<F>> {
    Box::pin(make())
}

/// Panics if anything is not as it should be.
pub async fn run() {
    let air = Air::default();
    let seen = Seen::default();
    let bluetooth = Bluetooth::new(Controller { air: &air, me: 0 });
    let work = async |device: &TestDevice<'_, '_>| {
        let phones = async {
            join(boxed(|| first_phone(&air)), boxed(|| second_phone(&air))).await;
            // The device hears of the end.
            Timer::after_millis(10).await;
        };
        select3(serve(device, &seen), serve(device, &seen), phones).await;
    };
    boxed(|| Test::run(bluetooth, work)).await.unwrap();

    assert_eq!(air.0[0].limit.get(), Some(BUFFERS.into()));
    let [shown, told] = air.0[0].shown.take();
    let first = [&[2, 1, 6, 17, 6][..], uuid(0).as_raw()].concat();
    assert_eq!(shown, first);
    assert_eq!(told, *b"\x1E\x09A name that has all 29 bytes.");
    let counts = [
        &seen.connections,
        &seen.most_at_once,
        &seen.now,
        &seen.paired,
        &seen.pairing_failed,
        &seen.writes,
    ];
    let writes = 2 * u32::from(WRITES);
    assert_eq!(counts.map(Cell::get), [3, 2, 0, 2, 0, writes]);
}
