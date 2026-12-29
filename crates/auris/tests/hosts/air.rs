//! Simple Bluetooth controllers, one for the device and one for each phone, that hand packets straight to
//! each other. They know only what the test needs, and check the flow control.

use super::alloc::{collections::VecDeque, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

use auris::embassy_time::{Duration, Instant, Timer};
use auris_bluetooth::{Link, Refused};

/// How many phones there are at most.
const PHONES: usize = 3;
/// The number of the connection with the first phone. The others follow. Both ends use the same.
const CONNECTION: u8 = 0x40;
/// The device has the address 0, and the phones 1, 2 and so on.
pub const fn address(side: usize) -> [u8; 6] {
    [1, 2, 3, 4, 5, side as u8]
}

#[derive(Default)]
pub struct Side {
    /// For the host.
    events: RefCell<VecDeque<Vec<u8>>>,
    data: RefCell<VecDeque<Vec<u8>>>,
    /// The packets of data from the other side, if a test wants to see them.
    pub heard: RefCell<Option<Vec<Vec<u8>>>>,
    /// Its own host gets none of them. It would keep answers that it has not asked for.
    pub deaf: Cell<bool>,
    waker: RefCell<Option<Waker>>,
    advertises: Cell<bool>,
    /// What everyone sees, and what the device tells to those who ask.
    pub shown: RefCell<[Vec<u8>; 2]>,
    /// The phone is connected.
    pub connected: Cell<bool>,
    connects: Cell<bool>,
    buffers: Cell<u16>,
    /// How many packets the host may have unread. `None` until it switches that on.
    pub limit: Cell<Option<u16>>,
    unread: Cell<u16>,
    pub most_unread: Cell<u16>,
    /// The test makes the host slow by keeping its data back.
    pub slow: Cell<bool>,
    /// The test itself reads the messages about values from `heard`, and the host does not see them.
    pub by_hand: Cell<bool>,
    /// The phone takes no packets, but stays connected. They wait here, in the controller of the sender.
    pub held: RefCell<Option<Vec<Vec<u8>>>>,
    /// The phone does not confirm that the device ends the connection, so it goes on.
    pub ignores_end: Cell<bool>,
    /// The driver takes one packet at a time, and needs so many microseconds for each. 0 for no limit.
    pub takes_time: Cell<u32>,
    ready_at: Cell<u64>,
    /// How many packets of data the controller has room for. 0 for the usual number.
    pub places: Cell<u8>,
    /// How strong its packets arrive at the other side.
    pub signal: Cell<i8>,
    /// How often its host has asked for that.
    pub signals_asked: Cell<u32>,
    /// Its controller does not answer that yet. The number of the connection waits here.
    pub signal_waits: RefCell<Option<Vec<u8>>>,
    key: Cell<Option<[u8; 16]>>,
    random: Cell<u8>,
}

impl Side {
    pub fn event(&self, bytes: &[u8]) {
        self.events.borrow_mut().push_back(bytes.into());
        self.wake();
    }
    pub fn wake(&self) {
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }
    fn complete(&self, command: [u8; 2], result: &[u8]) {
        let length = 3 + result.len() as u8;
        self.event(&[&[4, 0x0E, length, 1], &command[..], result].concat());
    }
    pub fn take(&self, packet: Vec<u8>) {
        if let Some(heard) = &mut *self.heard.borrow_mut() {
            heard.push(packet.clone());
        }
        if !self.deaf.get() && (!self.by_hand.get() || packet[7..9] != [4, 0]) {
            self.data.borrow_mut().push_back(packet);
            self.wake();
        }
    }
    /// How many packets of data the controller may pass to the driver now.
    fn room(&self) -> u16 {
        self.limit.get().map_or(u16::MAX, |n| n - self.unread.get())
    }
}

#[derive(Default)]
pub struct Air(pub [Side; 1 + PHONES]);

#[derive(Clone, Copy)]
pub struct Controller<'a> {
    pub air: &'a Air,
    /// 0 for the device.
    pub me: usize,
}

impl Controller<'_> {
    fn me(&self) -> &Side {
        &self.air.0[self.me]
    }
    /// The other end of a connection.
    fn peer(&self, connection: u8) -> &Side {
        let phone = usize::from(connection - CONNECTION) + 1;
        assert!(self.me == 0 || self.me == phone);
        &self.air.0[if self.me == 0 { phone } else { 0 }]
    }

    fn connect(&self) {
        let [device, phones @ ..] = &self.air.0;
        let waiting = |phone: &&Side| phone.connects.get();
        let Some(number) = phones.iter().position(|p| waiting(&p)) else {
            return;
        };
        if !device.advertises.get() {
            return;
        }
        device.advertises.set(false);
        phones[number].connects.set(false);
        phones[number].connected.set(true);
        let connection = CONNECTION + number as u8;
        for (side, role, other) in [(device, 1, number + 1), (&phones[number], 0, 0)] {
            // 24 * 1.25 ms between meetings, and lost after 400 * 10 ms.
            side.event(
                &[
                    &[4, 0x3E, 19, 1, 0, connection, 0, role, 0][..],
                    &address(other),
                    &[24, 0, 0, 0, 144, 1, 0],
                ]
                .concat(),
            );
        }
    }

    /// Answers the question how strong the signal is.
    pub fn tell_signal(&self, connection: u8) {
        let phone = self.peer(connection);
        let is_there = [self.me(), phone].iter().any(|side| side.connected.get());
        // Or there is no such connection.
        let status = if is_there { 0 } else { 2 };
        let signal = phone.signal.get() as u8;
        let result = [status, connection, 0, signal];
        self.me().complete([0x05, 0x14], &result);
    }

    fn command(&self, command: [u8; 2], settings: &[u8]) {
        let me = self.me();
        let done = |result: &[u8]| me.complete(command, result);
        let status = || me.event(&[4, 0x0F, 4, 0, 1, command[0], command[1]]);
        match u16::from_le_bytes(command) {
            0x2018 => panic!("the host has asked the controller for a random number"),
            // Event masks, filters, and what to advertise.
            0x0C03 | 0x0C01 | 0x0C63 | 0x2001 | 0x2006 | 0x2010 | 0x2011 | 0x202E => done(&[0]),
            kind @ (0x2008 | 0x2009) => {
                let shown = &settings[1..][..settings[0].into()];
                me.shown.borrow_mut()[usize::from(kind - 0x2008)] = shown.into();
                done(&[0]);
            }
            // Bluetooth 4.2, by nobody.
            0x1001 => done(&[0, 8, 14, 0, 8, 0xFF, 0xFF, 1, 0]),
            // The list for changing addresses. This controller does not know such commands.
            0x2027..=0x2029 | 0x202D | 0x204E => done(&[1]),
            0x1009 => done(&[&[0], &address(self.me)[..]].concat()),
            0x2002 => {
                let places = me.places.get();
                done(&[0, 251, 0, if places > 0 { places } else { 10 }]);
            }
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
                let [1, connection, 0, packets, 0] = *settings else {
                    panic!("{settings:?}")
                };
                self.peer(connection);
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
            0x1405 => {
                me.signals_asked.update(|n| n + 1);
                match &mut *me.signal_waits.borrow_mut() {
                    Some(waits) => waits.push(settings[0]),
                    None => self.tell_signal(settings[0]),
                }
            }
            // Encrypt: the other side is asked for the same key.
            0x2019 => {
                me.key.set(Some(settings[12..].try_into().unwrap()));
                status();
                let ask = [&[4, 0x3E, 13, 5], &settings[..12]].concat();
                self.peer(settings[0]).event(&ask);
            }
            0x201A => {
                let connection = settings[0];
                done(&[0, connection, 0]);
                let peer = self.peer(connection);
                let right = peer.key.take() == Some(settings[2..].try_into().unwrap());
                let result = if right { [0, 1] } else { [6, 0] };
                for side in [me, peer] {
                    side.event(&[4, 0x08, 4, result[0], connection, 0, result[1]]);
                }
            }
            0x0406 => {
                status();
                let connection = settings[0];
                let peer = self.peer(connection);
                if peer.ignores_end.get() {
                    return;
                }
                if [me, peer].iter().any(|side| side.connected.replace(false)) {
                    let gone = |reason| [4, 0x05, 4, 0, connection, 0, reason];
                    me.event(&gone(0x16));
                    peer.event(&gone(settings[2]));
                }
            }
            other => panic!("command {other:#06x} {settings:?}"),
        }
    }
}

impl Link for Controller<'_> {
    const CONNECTIONS: usize = PHONES;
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

    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>> {
        let time = self.me().takes_time.get();
        if time > 0 {
            let ready_at = Instant::from_ticks(self.me().ready_at.get());
            if Instant::now() < ready_at {
                let _ = pin!(Timer::at(ready_at)).poll(cx);
                return Poll::Pending;
            }
            let next = Instant::now() + Duration::from_micros(time.into());
            self.me().ready_at.set(next.as_ticks());
        }
        match packet {
            [1, low, high, length, settings @ ..] => {
                assert_eq!(settings.len(), usize::from(*length));
                self.command([*low, *high], settings);
            }
            [2, connection, flags, ..] => {
                let mut packet = packet.to_vec();
                // The first part of a message has another mark when it arrives.
                packet[2] = if flags >> 4 & 3 == 0 { 0x20 } else { *flags };
                // The host answers a failed pairing by saying the same back. With two of it, that would
                // never end. A real phone says nothing.
                let failed = packet[5..].starts_with(&[2, 0, 6, 0, 5]);
                if self.me == 0 || !failed {
                    let peer = self.peer(*connection);
                    if let Some(held) = &mut *peer.held.borrow_mut() {
                        held.push(packet);
                        return Poll::Ready(Ok(()));
                    }
                    peer.take(packet);
                }
                self.me().event(&[4, 0x13, 5, 1, *connection, 0, 1, 0]);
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
