//! Two of the real Bluetooth hosts on our transport, one as the device and one as the phone. Below
//! them are two simple controllers that hand packets straight to each other. They know only what
//! this test needs, and check the flow control.
//!
//! Runs on this computer in `host.rs`, and on the chip in the `async-test` example.

#![allow(dead_code, reason = "the services are only used by their numbers")]

extern crate alloc;

use alloc::{collections::VecDeque, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    task::{Context, Poll, Waker},
};

use auris_bluetooth::{BUFFERS, Hci, Link, Refused};
use bt_hci::{cmd::info::ReadLocalVersionInformation, param::Status};
use embassy_futures::{
    join::join,
    select::{Either, select, select3},
};
use embassy_time::{Instant, Timer};
use trouble_host::prelude::*;

// The controllers.

const CONNECTION: [u8; 2] = [0x40, 0];

#[derive(Default)]
struct Side {
    /// For the host.
    events: RefCell<VecDeque<Vec<u8>>>,
    data: RefCell<VecDeque<Vec<u8>>>,
    waker: RefCell<Option<Waker>>,
    address: Cell<[u8; 6]>,
    advertises: Cell<bool>,
    connects: Cell<bool>,
    buffers: Cell<u16>,
    /// How many packets the host may have unread. `None` until it switches that on.
    limit: Cell<Option<u16>>,
    unread: Cell<u16>,
    most_unread: Cell<u16>,
    /// The test makes the host slow by keeping its data back.
    slow: Cell<bool>,
    key: Cell<Option<[u8; 16]>>,
    random: Cell<u8>,
}

impl Side {
    fn event(&self, bytes: &[u8]) {
        self.events.borrow_mut().push_back(bytes.into());
        self.wake();
    }
    fn wake(&self) {
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }
    fn complete(&self, command: [u8; 2], result: &[u8]) {
        let length = 3 + result.len() as u8;
        self.event(&[&[4, 0x0E, length, 1], &command[..], result].concat());
    }
    /// How many packets of data the controller may pass to the driver now.
    fn room(&self) -> u16 {
        self.limit.get().map_or(u16::MAX, |n| n - self.unread.get())
    }
}

#[derive(Default)]
struct Air([Side; 2]);

#[derive(Clone, Copy)]
struct Controller<'a> {
    air: &'a Air,
    me: usize,
}

impl Controller<'_> {
    fn me(&self) -> &Side {
        &self.air.0[self.me]
    }
    fn peer(&self) -> &Side {
        &self.air.0[1 - self.me]
    }

    fn connect(&self) {
        let (me, peer) = (self.me(), self.peer());
        let ((true, _, device, phone) | (_, true, phone, device)) = (
            me.advertises.get() && peer.connects.get(),
            me.connects.get() && peer.advertises.get(),
            me,
            peer,
        ) else {
            return;
        };
        device.advertises.set(false);
        phone.connects.set(false);
        for (side, role, other) in [(device, 1, phone), (phone, 0, device)] {
            // 24 * 1.25 ms between meetings, and lost after 400 * 10 ms.
            side.event(
                &[
                    &[4, 0x3E, 19, 1, 0, CONNECTION[0], CONNECTION[1], role, 1][..],
                    &other.address.get(),
                    &[24, 0, 0, 0, 144, 1, 0],
                ]
                .concat(),
            );
        }
    }

    fn command(&self, command: [u8; 2], settings: &[u8]) {
        let me = self.me();
        let done = |result: &[u8]| me.complete(command, result);
        let status = || me.event(&[4, 0x0F, 4, 0, 1, command[0], command[1]]);
        match u16::from_le_bytes(command) {
            0x2018 => panic!("the host has asked the controller for a random number"),
            // Event masks, filters, and what to advertise.
            0x0C03 | 0x0C01 | 0x0C63 | 0x2001 | 0x2006 | 0x2008 | 0x2009 | 0x2010 | 0x2011
            | 0x202E => done(&[0]),
            0x2005 => {
                me.address.set(settings.try_into().unwrap());
                done(&[0]);
            }
            // Bluetooth 4.2, by nobody.
            0x1001 => done(&[0, 8, 14, 0, 8, 0xFF, 0xFF, 1, 0]),
            0x1009 => done(&[0, 1, 2, 3, 4, 5, 6]),
            0x2002 => done(&[0, 251, 0, 10]),
            0x200F => done(&[0, 12]),
            0x0C33 => {
                let [251, 0, 0, packets, 0, 0, 0] = *settings else {
                    panic!("{settings:?}")
                };
                me.buffers.set(packets.into());
                done(&[0]);
            }
            0x0C31 => {
                assert_eq!(settings, [1]);
                me.limit.set(Some(me.buffers.get()));
                done(&[0]);
            }
            0x0C35 => {
                let [1, low, high, packets, 0] = *settings else {
                    panic!("{settings:?}")
                };
                assert_eq!([low, high], CONNECTION);
                me.unread.set(me.unread.get() - u16::from(packets));
                me.wake();
            }
            0x200A => {
                me.advertises.set(settings == [1]);
                done(&[0]);
                self.connect();
            }
            0x200D => {
                me.connects.set(true);
                status();
                self.connect();
            }
            // Encrypt: the other side is asked for the same key.
            0x2019 => {
                me.key.set(Some(settings[12..].try_into().unwrap()));
                status();
                let ask = [&[4, 0x3E, 13, 5], &settings[..12]].concat();
                self.peer().event(&ask);
            }
            0x201A => {
                done(&[0, CONNECTION[0], CONNECTION[1]]);
                let right = self.peer().key.take() == Some(settings[2..].try_into().unwrap());
                let result = if right { [0, 1] } else { [6, 0] };
                for side in &self.air.0 {
                    side.event(&[
                        4,
                        0x08,
                        4,
                        result[0],
                        CONNECTION[0],
                        CONNECTION[1],
                        result[1],
                    ]);
                }
            }
            0x0406 => {
                status();
                let gone = |reason| [4, 0x05, 4, 0, CONNECTION[0], CONNECTION[1], reason];
                me.event(&gone(0x16));
                self.peer().event(&gone(settings[2]));
            }
            other => panic!("command {other:#06x} {settings:?}"),
        }
    }
}

impl Link for Controller<'_> {
    type Packet = Vec<u8>;

    fn poll_receive(&self, cx: &mut Context) -> Poll<Vec<u8>> {
        let me = self.me();
        me.waker.replace(Some(cx.waker().clone()));
        if me.slow.get() {
            // Meanwhile the driver would fill its memory, as far as the controller lets it.
            let held = me.data.borrow().len().min(me.room().into()) as u16;
            me.most_unread
                .set(me.most_unread.get().max(me.unread.get() + held));
            return Poll::Pending;
        }
        if let Some(event) = me.events.borrow_mut().pop_front() {
            return Poll::Ready(event);
        }
        if me.room() == 0 {
            return Poll::Pending;
        }
        let Some(data) = me.data.borrow_mut().pop_front() else {
            return Poll::Pending;
        };
        me.unread.set(me.unread.get() + 1);
        me.most_unread
            .set(me.most_unread.get().max(me.unread.get()));
        Poll::Ready(data)
    }

    fn poll_send(&self, _: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>> {
        match packet {
            [1, low, high, length, settings @ ..] => {
                assert_eq!(settings.len(), usize::from(*length));
                self.command([*low, *high], settings);
            }
            [2, _, flags, ..] => {
                let mut packet = packet.to_vec();
                // The first part of a message has another mark when it arrives.
                packet[2] = if flags >> 4 & 3 == 0 { 0x20 } else { *flags };
                self.peer().data.borrow_mut().push_back(packet);
                self.peer().wake();
                self.me()
                    .event(&[4, 0x13, 5, 1, CONNECTION[0], CONNECTION[1], 1, 0]);
            }
            _ => panic!("{packet:?}"),
        }
        Poll::Ready(Ok(()))
    }

    /// Not random, but different each time.
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused> {
        let me = self.me();
        me.random.set(me.random.get() + 1);
        bytes.fill(me.random.get() + 100 * self.me as u8);
        Ok(())
    }
}

// The hosts.

#[gatt_server]
struct Server {
    test: TestService,
}

#[gatt_service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct TestService {
    #[characteristic(
        uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20",
        read,
        permissions(encrypted),
        value = 42
    )]
    secret: u8,
    #[characteristic(uuid = "6b2f0002-7f0a-4c39-9d3c-1f6a3d1c5e20", write_without_response)]
    sink: u8,
}

const DEVICE: [u8; 6] = [1, 2, 3, 4, 5, 0xC0];
const PHONE: [u8; 6] = [1, 2, 3, 4, 5, 0xC1];
const WRITES: u8 = 100;

async fn device(air: &Air) {
    let hci = Hci::new(Controller { air, me: 0 });
    hci.allow_pairing_until(Instant::MAX);
    let mut resources: HostResources<_, DefaultPacketPool, 1, 2> = HostResources::new();
    let stack = trouble_host::new(ExternalController::<_, 1>::new(&hci), &mut resources)
        .set_random_address(Address::random(DEVICE))
        .build();
    let mut runner = stack.runner();
    let mut peripheral = stack.peripheral();
    let server = Server::new_with_config(GapConfig::default("Test")).unwrap();
    let work = async {
        let version = stack
            .command(ReadLocalVersionInformation::new())
            .await
            .unwrap();
        assert_eq!({ version.company_identifier }, 0xFFFF);
        assert_eq!(air.0[0].limit.get(), Some(BUFFERS.into()));

        for _ in 0..2 {
            let advertisement = Advertisement::ConnectableScannableUndirected {
                adv_data: &[2, 1, 6],
                scan_data: &[],
            };
            let connection = peripheral
                .advertise(&Default::default(), advertisement)
                .await
                .unwrap()
                .accept()
                .await
                .unwrap()
                .with_attribute_server(&server)
                .unwrap();
            let (mut paired, mut refused, mut last) = (false, 0, 0);
            let reason = loop {
                match connection.next().await {
                    GattConnectionEvent::Disconnected { reason } => break reason,
                    GattConnectionEvent::PairingComplete { security_level, .. } => {
                        assert_eq!(security_level, SecurityLevel::Encrypted);
                        paired = true;
                    }
                    GattConnectionEvent::PairingFailed(error) => panic!("{error:?}"),
                    GattConnectionEvent::Gatt { event } => {
                        match &event {
                            GattEvent::NotAllowed(_) => refused += 1,
                            GattEvent::Write(write) => write.with_data(|_, data| {
                                assert_eq!(data, [last + 1], "a write is lost");
                                last = data[0];
                            }),
                            _ => {}
                        }
                        event.accept().unwrap().send().await;
                    }
                    _ => {}
                }
            };
            assert_eq!(reason, Status::REMOTE_USER_TERMINATED_CONN);
            assert_eq!((paired, refused, last), (true, 1, WRITES));
        }
    };
    let Either::Second(()) = select(runner.run(), work).await else {
        panic!("the device's host has stopped");
    };
}

async fn phone(air: &Air) {
    let hci = Hci::new(Controller { air, me: 1 });
    hci.allow_pairing_until(Instant::MAX);
    let mut resources: HostResources<_, DefaultPacketPool, 1, 2> = HostResources::new();
    let stack = trouble_host::new(ExternalController::<_, 1>::new(&hci), &mut resources)
        .set_random_address(Address::random(PHONE))
        .build();
    let mut runner = stack.runner();
    let mut central = stack.central();
    let work = async {
        for _ in 0..2 {
            let config = ConnectConfig {
                connect_params: Default::default(),
                scan_config: ScanConfig {
                    filter_accept_list: &[Address::random(DEVICE)],
                    ..Default::default()
                },
            };
            let connection = central.connect(&config).await.unwrap();
            let client = GattClient::<_, _, 10>::new(&stack, &connection)
                .await
                .unwrap();
            let use_it = async {
                let service =
                    Uuid::new_long(0x6b2f0000_7f0a_4c39_9d3c_1f6a3d1c5e20_u128.to_le_bytes());
                let services = client.services_by_uuid(&service).await.unwrap();
                let find = |n: u128| {
                    let uuid = 0x6b2f0000_7f0a_4c39_9d3c_1f6a3d1c5e20_u128 + (n << 96);
                    Uuid::new_long(uuid.to_le_bytes())
                };
                let secret: Characteristic<u8> = client
                    .characteristic_by_uuid(&services[0], &find(1))
                    .await
                    .unwrap();
                let sink: Characteristic<u8> = client
                    .characteristic_by_uuid(&services[0], &find(2))
                    .await
                    .unwrap();

                // Only after pairing.
                let mut value = [0];
                assert!(
                    client
                        .read_characteristic(&secret, &mut value)
                        .await
                        .is_err()
                );
                connection.request_security().unwrap();
                loop {
                    match connection.next().await {
                        ConnectionEvent::PairingComplete { .. } => break,
                        ConnectionEvent::PairingFailed(error) => panic!("{error:?}"),
                        _ => {}
                    }
                }
                client
                    .read_characteristic(&secret, &mut value)
                    .await
                    .unwrap();
                assert_eq!(value, [42]);

                // Many packets for a device that does not read them for a while.
                air.0[0].slow.set(true);
                for n in 1..=WRITES {
                    client
                        .write_characteristic_without_response(&sink, &[n])
                        .await
                        .unwrap();
                }
                Timer::after_millis(100).await;
                air.0[0].slow.set(false);
                air.0[0].wake();
                Timer::after_millis(100).await;
            };
            let slow_wakes = async {
                loop {
                    Timer::after_millis(1).await;
                    air.0[0].wake();
                }
            };
            select3(client.task(), use_it, slow_wakes).await;
            assert_eq!(air.0[0].most_unread.get(), BUFFERS.into());
            connection.disconnect();
            while !matches!(
                connection.next().await,
                ConnectionEvent::Disconnected { .. }
            ) {}
        }
    };
    let Either::Second(()) = select(runner.run(), work).await else {
        panic!("the phone's host has stopped");
    };
}

/// Connects them twice. Panics if anything is not as it should be.
pub async fn run() {
    let air = Air::default();
    join(device(&air), phone(&air)).await;
}
