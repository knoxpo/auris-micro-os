//! A phone that remembers the layout of a device, and then meets one at the same address with another
//! layout, such as a newer version of its program. Only for this computer.

use core::cell::Cell;
use std::ops::ControlFlow;

use auris::{
    bluetooth::{Bluetooth, Device, Event},
    embassy_futures::select::select,
    embassy_time::Timer,
};
use trouble_host::prelude::*;

use super::{
    faults::say,
    hosts::{
        Client,
        air::{Air, Controller},
        boxed, refused, with_client,
    },
};

macro_rules! devices {
    ($($name:ident { $($values:tt)* })*) => { $(
        mod $name {
            use auris::bluetooth;

            #[bluetooth::device(name = "Layout")]
            pub struct Device {
                pub service: Service,
            }
            #[bluetooth::service(uuid = 0x1234)]
            pub struct Service { $($values)* }
        }
    )* };
}
devices! {
    first {
        #[value(uuid = 1, read, write, notify, initial = 11)]
        a: u8,
    }
    // The same layout with other values, and with a value that needs pairing.
    other_value {
        #[value(uuid = 1, read, write, notify, initial = 12)]
        a: u8,
    }
    paired {
        #[value(uuid = 1, read, write, notify, paired)]
        a: u8,
    }
    // Other layouts. The first one has another value where `a` was.
    one_before {
        #[value(uuid = 2, read, write, notify, initial = 22)]
        b: u8,
        #[value(uuid = 1, read, write, notify, initial = 21)]
        a: u8,
    }
    one_behind {
        #[value(uuid = 1, read, write, notify)]
        a: u8,
        #[value(uuid = 2, read)]
        b: u8,
    }
    other_uuid {
        #[value(uuid = 3, read, write, notify)]
        a: u8,
    }
    other_use {
        #[value(uuid = 1, read, notify)]
        a: u8,
    }
    // As many values with `notify` as a device can have.
    full {
        #[value(uuid = 1, notify)]
        a: u8,
        #[value(uuid = 2, notify)]
        b: u8,
        #[value(uuid = 3, notify)]
        c: u8,
        #[value(uuid = 4, notify)]
        d: u8,
        #[value(uuid = 5, notify)]
        e: u8,
        #[value(uuid = 6, notify)]
        f: u8,
        #[value(uuid = 7, notify)]
        g: u8,
        #[value(uuid = 8, notify)]
        h: u8,
        #[value(uuid = 9, notify)]
        i: u8,
    }
}

/// Runs that device for as long as the phone takes.
macro_rules! run {
    ($device:ident, $air:expr, $phone:expr) => {{
        let bluetooth = Bluetooth::new(Controller { air: $air, me: 0 });
        let work = async |device: &Device<'_, $device::Device, Controller<'_>>| {
            let serve = async {
                loop {
                    let phone = device.advertise().await.unwrap();
                    while !matches!(phone.next().await, Event::Disconnected(_)) {}
                }
            };
            select(serve, $phone).await;
        };
        boxed(|| $device::Device::run(bluetooth, work))
            .await
            .unwrap();
    }};
}

/// The hash of the layout, asked for as the standard wants it: by the UUID, in the whole table.
async fn hash(client: &Client<'_, '_>) -> Option<[u8; 16]> {
    let uuid = Uuid::new_short(0x2B2A);
    let take = |_, data: &[u8]| ControlFlow::Break(data.try_into().unwrap());
    client.read_by_type(1, 0xFFFF, &uuid, take).await.unwrap()
}

async fn find(client: &Client<'_, '_>, service: u16, value: u16) -> Option<Characteristic<[u8]>> {
    let services = client.services_by_uuid(&Uuid::new_short(service)).await;
    let service = &services.unwrap()[0];
    let uuid = Uuid::new_short(value);
    client.characteristic_by_uuid(service, &uuid).await.ok()
}

/// What a phone uses to find out whether its memory is still right. Both are from the standard.
#[derive(Clone, Copy, PartialEq, Debug)]
enum By {
    /// It compares the hash.
    Hash,
    /// It has not paired. So it looks again on each connection, unless the device has no Service Changed,
    /// which means that the layout never changes.
    ServiceChanged,
}

#[derive(Clone, Copy)]
struct Memory {
    hash: Option<[u8; 16]>,
    /// The handle of `a`.
    a: u16,
}

/// Reads `a`. Says too whether the phone had to look where it is.
async fn read_a(client: &Client<'_, '_>, memory: &Cell<Option<Memory>>, by: By) -> (u8, bool) {
    let known = match (memory.get(), by) {
        (Some(known), By::Hash) if hash(client).await == known.hash => Some(known),
        (Some(known), By::ServiceChanged) if find(client, 0x1801, 0x2A05).await.is_none() => {
            Some(known)
        }
        _ => None,
    };
    let now = match known {
        Some(known) => known,
        None => Memory {
            hash: hash(client).await,
            a: find(client, 0x1234, 1).await.unwrap().handle,
        },
    };
    memory.set(Some(now));
    let mut value = [0];
    client.read_handle(now.a, &mut value).await.unwrap();
    (value[0], known.is_none())
}

async fn a_phone_notices(by: By) {
    let memory = Cell::new(None);
    macro_rules! read_a {
        ($device:ident) => {{
            let air = Air::default();
            let seen = Cell::new(None);
            let phone = with_client(&air, 1, 1, async |client, _| {
                seen.set(Some(read_a(client, &memory, by).await));
            });
            run!($device, &air, phone);
            seen.get().unwrap()
        }};
    }
    // Only the hash saves the phone a search.
    let always = by == By::ServiceChanged;
    assert_eq!(read_a!(first), (11, true));
    assert_eq!(read_a!(first), (11, always));
    assert_eq!(read_a!(one_before), (21, true), "by {by:?}");
    assert_eq!(read_a!(one_before), (21, always));
    assert_eq!(read_a!(first), (11, true));
}

async fn the_hash_is_of_the_layout_only() {
    macro_rules! hash {
        ($device:ident) => {{
            let air = Air::default();
            let seen = Cell::new(None);
            let phone = with_client(&air, 1, 1, async |client, _| {
                seen.set(hash(client).await);
            });
            run!($device, &air, phone);
            seen.get().expect("the device has a hash")
        }};
    }
    // Made with openssl, from a list of the entries that was written by hand:
    //   0100 0028 0018, 0200 0328 020300002a, 0400 0328 020500012a, 0600 0328 020700a62a,
    //   0800 0028 0118, 0900 0328 200a00052a, 0b00 0229, 0c00 0328 020d002a2b,
    //   0e00 0028 3412, 0f00 0328 1a10000100, 1100 0229
    // openssl mac -cipher AES-128-CBC -macopt hexkey:<32 times 0> -in <these bytes> CMAC
    let layout = 0x45CD0AEC30384B20FFA0AF77C4F67A67_u128.to_le_bytes();
    assert_eq!(hash!(first), layout);
    assert_eq!(hash!(other_value), layout);
    assert_eq!(hash!(paired), layout);
    let mut seen = vec![layout];
    let others = [
        hash!(one_before),
        hash!(one_behind),
        hash!(other_uuid),
        hash!(other_use),
    ];
    for other in others {
        assert!(!seen.contains(&other));
        seen.push(other);
    }

    // The same connection, while the value changes and the phone subscribes.
    let air = Air::default();
    let phone = with_client(&air, 1, 1, async |client, _| {
        let a = find(client, 0x1234, 1).await.unwrap();
        client.write_characteristic(&a, &[99]).await.unwrap();
        client.subscribe(&a, false).await.unwrap();
        let mut value = [0];
        client.read_characteristic(&a, &mut value).await.unwrap();
        assert_eq!((value, hash(client).await), ([99], Some(layout)));
    });
    run!(first, &air, phone);
}

/// A phone that has not paired can subscribe to Service Changed, also in a full device, and learns
/// nothing from it.
async fn service_changed_is_quiet() {
    /// Its declaration, itself, and where to subscribe.
    const CHANGED: [u16; 3] = [9, 10, 11];
    /// Where to subscribe to the ninth value.
    const LAST: u16 = 13 + 1 + 9 * 3;

    let air = Air::default();
    air.0[1].heard.replace(Some(Vec::new()));
    let phone = with_client(&air, 1, 1, async |client, _| {
        let mut value = [0; 5];
        // It is there, and all that a phone may do is to subscribe.
        let length = client.read_handle(CHANGED[0], &mut value).await.unwrap();
        assert_eq!(value[..length], [0x20, CHANGED[1] as u8, 0, 0x05, 0x2A]);
        let not_read = AttErrorCode::READ_NOT_PERMITTED;
        let read = client.read_handle(CHANGED[1], &mut value).await;
        assert!(refused(read, not_read));
        let take = |_, _: &[u8]| ControlFlow::Break(());
        let uuid = Uuid::new_short(0x2A05);
        let read = client.read_by_type(1, 0xFFFF, &uuid, take).await;
        assert!(refused(read, not_read));
        let write = client.write_handle(CHANGED[1], &[1, 0, 1, 0]).await;
        assert!(refused(write, AttErrorCode::WRITE_NOT_PERMITTED));

        for (place, how) in [(CHANGED[2], 2), (LAST, 1)] {
            for now in [0, how] {
                let length = client.read_handle(place, &mut value).await.unwrap();
                assert_eq!(value[..length], [now, 0]);
                client.write_handle(place, &[how, 0]).await.unwrap();
            }
            // That is always two bytes. A phone that remembers a value at this handle may write others.
            for bytes in [&[][..], &[0], &[0, 0, 0]] {
                let write = client.write_handle(place, bytes).await;
                let wrong_length = AttErrorCode::INVALID_ATTRIBUTE_VALUE_LENGTH;
                assert!(refused(write, wrong_length), "{bytes:?}");
            }
            let length = client.read_handle(place, &mut value).await.unwrap();
            assert_eq!(value[..length], [how, 0]);
        }
        let behind = client.read_handle(LAST + 1, &mut value).await;
        assert!(refused(behind, AttErrorCode::INVALID_HANDLE));
        // Nothing has changed, so the phone hears of no change.
        Timer::after_millis(5).await;
        let heard = air.0[1].heard.take().unwrap();
        assert!(!heard.is_empty() && heard.iter().all(|packet| packet[9] != 0x1D));

        // The right guess and a wrong one. Last, because the client does not know of these questions.
        for last in [0xFF, 0xFE] {
            let guess = [6, 1, 0, 0xFF, 0xFF, 0x05, 0x2A, 1, 0, 0xFF, last];
            assert_eq!(say(&air, &guess).await, [1, 6, 0, 0, 0x0A]);
        }
    });
    run!(full, &air, phone);
}

pub async fn run() {
    a_phone_notices(By::Hash).await;
    a_phone_notices(By::ServiceChanged).await;
    the_hash_is_of_the_layout_only().await;
    service_changed_is_quiet().await;
}
