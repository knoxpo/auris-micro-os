//! Simple Bluetooth controllers for phones that hide their address and come back, and for strangers. The
//! one of the device may be able to tell the changing addresses of phones, or not. They do not check the flow
//! control, which `hosts/air.rs` does.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    pin::pin,
    task::{Context, Poll, Waker},
};

use auris::embassy_time::{Instant, Timer};
use auris_bluetooth::{Link, Refused};
use trouble_host::{IdentityResolvingKey, prelude::BdAddr};

/// How many phones can be near at once.
pub const PHONES: usize = 3;
/// The number of the connection with the first phone. The others follow. Both ends use the same.
const CONNECTION: u8 = 0x40;
pub const DEVICE: [u8; 6] = [1, 2, 3, 4, 5, 0];
/// The channels for values and for pairing.
pub const VALUES: u8 = 4;
pub const PAIRING: u8 = 6;

/// An address, and whether it is a random one.
pub type Address = (bool, [u8; 6]);
/// Changes what a phone sends, from the channel on.
type Change = Box<dyn Fn(&mut Vec<u8>)>;

#[derive(Default)]
pub struct Side {
    packets: RefCell<VecDeque<Vec<u8>>>,
    waker: RefCell<Option<Waker>>,
    advertises: Cell<bool>,
    connects: Cell<bool>,
    pub connected: Cell<bool>,
    encrypted: Cell<bool>,
    key: Cell<Option<[u8; 16]>>,
    /// What its host believes is its address, and what the others see.
    pub own: Cell<[u8; 6]>,
    pub shown: Cell<Address>,
    /// What came on the channel for values. The host of a phone does not get it.
    values: RefCell<VecDeque<Vec<u8>>>,
    pub change: RefCell<Option<Change>>,
    /// Its host hears nothing of keys and pairing.
    pub deaf: Cell<bool>,
    /// The controller of the device tells of the encryption only when the connection ends.
    pub is_slow: Cell<bool>,
    held: RefCell<Option<Vec<u8>>>,
    /// The phone goes just when the device answers with the key.
    pub vanishes: Cell<bool>,
    /// The controller needs so many microseconds for each packet of data, and takes no other one meanwhile.
    pub takes_us: Cell<u64>,
    ready_at: Cell<u64>,
}

impl Side {
    pub fn give(&self, packet: &[u8]) {
        self.packets.borrow_mut().push_back(packet.into());
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }
    fn complete(&self, command: [u8; 2], result: &[u8]) {
        let length = 3 + result.len() as u8;
        self.give(&[&[4, 0x0E, length, 1], &command[..], result].concat());
    }
}

#[derive(Default)]
pub struct Air {
    /// The device has the number 0.
    pub sides: [Side; 1 + PHONES],
    /// The controller of the device can tell changing addresses.
    pub resolves: bool,
    /// For an address that it cannot tell, it sends the longer event, as the ESP32 does.
    pub longer: Cell<bool>,
    /// Whose, with the key for it.
    list: RefCell<Vec<(Address, [u8; 16])>>,
    random: Cell<u8>,
    /// How often the controller of the device has told whose address that is.
    pub told: Cell<u32>,
}

impl Air {
    pub fn new(resolves: bool) -> Self {
        let air = Self {
            resolves,
            ..Default::default()
        };
        air.sides[0].own.set(DEVICE);
        air.sides[0].shown.set((false, DEVICE));
        air
    }

    pub fn controller(&self, me: usize) -> Controller<'_> {
        Controller { air: self, me }
    }

    /// Sends a message as a phone, below its host.
    pub fn send(&self, phone: usize, channel: u8, message: &[u8]) {
        if self.sides[phone].connected.get() {
            let (length, connection) = (message.len() as u8, CONNECTION + phone as u8 - 1);
            let before = [2, connection, 0x20, length + 4, 0, length, 0, channel, 0];
            self.sides[0].give(&[&before, message].concat());
        }
    }

    /// Sends the start of a message that has `whole` bytes in all.
    pub fn begin(&self, phone: usize, channel: u8, whole: u8, start: &[u8]) {
        let (length, connection) = (start.len() as u8, CONNECTION + phone as u8 - 1);
        let before = [2, connection, 0x20, length + 4, 0, whole, 0, channel, 0];
        self.sides[0].give(&[&before, start].concat());
    }
    /// And more of it.
    pub fn go_on(&self, phone: usize, more: &[u8]) {
        let before = [2, CONNECTION + phone as u8 - 1, 0x10, more.len() as u8, 0];
        self.sides[0].give(&[&before, more].concat());
    }

    /// What came for a phone since the last time.
    pub fn values(&self, phone: usize) -> Vec<Vec<u8>> {
        self.sides[phone].values.take().into()
    }

    /// Encrypts with this key, below the host of the phone.
    pub fn encrypt(&self, phone: usize, key: [u8; 16]) {
        self.sides[phone].deaf.set(true);
        let settings = [&[CONNECTION + phone as u8 - 1, 0][..], &[0; 10], &key].concat();
        self.controller(phone).command([0x19, 0x20], &settings);
    }
}

#[derive(Clone, Copy)]
pub struct Controller<'a> {
    air: &'a Air,
    me: usize,
}

impl Controller<'_> {
    fn me(&self) -> &Side {
        &self.air.sides[self.me]
    }
    /// The phone of a connection, and the other end.
    fn ends(&self, connection: u8) -> (&Side, &Side) {
        let number = usize::from(connection - CONNECTION) + 1;
        assert!(self.me == 0 || self.me == number);
        let phone = &self.air.sides[number];
        let peer = if self.me == 0 { number } else { 0 };
        (phone, &self.air.sides[peer])
    }

    fn connect(&self) {
        let [device, phones @ ..] = &self.air.sides;
        let Some(number) = phones.iter().position(|p| p.connects.get()) else {
            return;
        };
        if !device.advertises.replace(false) {
            return;
        }
        let phone = &phones[number];
        phone.connects.set(false);
        phone.connected.set(true);
        phone.encrypted.set(false);
        let connection = CONNECTION + number as u8;
        // The device meets a phone. If its controller knows whose address that is, it says so.
        let (is_random, address) = phone.shown.get();
        let list = self.air.list.borrow();
        let mut known = list.iter().filter(|(_, key)| {
            let key = IdentityResolvingKey::from_le_bytes(*key);
            is_random && key.is_some_and(|key| key.resolve_address(&BdAddr::new(address)))
        });
        let times = [24, 0, 0, 0, 144, 1, 0];
        let begin = |length, kind, role| [4, 0x3E, length, kind, 0, connection, 0, role];
        let known = known.next().filter(|_| self.air.resolves);
        device.give(&match known {
            None if self.air.longer.get() => {
                let start = begin(31, 10, 1);
                let kind = [is_random.into()];
                [&start[..], &kind, &address, &[0; 12], &times].concat()
            }
            None => [
                &begin(19, 1, 1)[..],
                &[is_random.into()],
                &address[..],
                &times,
            ]
            .concat(),
            Some(((is_random, own), _)) => {
                self.air.told.update(|n| n + 1);
                let kind = 2 + u8::from(*is_random);
                let start = begin(31, 10, 1);
                [&start[..], &[kind], &own[..], &[0; 6], &address, &times].concat()
            }
        });
        // The phone knows what address it shows.
        let local = if is_random && address[5] >> 6 == 1 {
            address
        } else {
            [0; 6]
        };
        phone.give(
            &[
                &begin(31, 10, 0)[..],
                &[0],
                &DEVICE[..],
                &local,
                &[0; 6],
                &times,
            ]
            .concat(),
        );
    }

    fn command(&self, command: [u8; 2], settings: &[u8]) {
        let me = self.me();
        let done = |result: &[u8]| me.complete(command, result);
        let status = || me.give(&[4, 0x0F, 4, 0, 1, command[0], command[1]]);
        let is_device = self.me == 0;
        match u16::from_le_bytes(command) {
            // The list for changing addresses. This controller does not know such commands.
            0x2027..=0x2029 | 0x202D | 0x204E if is_device && !self.air.resolves => done(&[1]),
            kind @ 0x2027..=0x2029 => {
                if is_device {
                    let mut list = self.air.list.borrow_mut();
                    let address = || (settings[0] != 0, settings[1..7].try_into().unwrap());
                    match kind {
                        0x2027 => list.push((address(), settings[7..23].try_into().unwrap())),
                        0x2028 => list.retain(|(who, _)| *who != address()),
                        _ => list.clear(),
                    }
                }
                done(&[0]);
            }
            0x0C03 | 0x0C01 | 0x0C63 | 0x0C33 | 0x0C31 | 0x2001 | 0x2005 | 0x2006 | 0x2008
            | 0x2009 | 0x2010 | 0x2011 | 0x202D | 0x202E | 0x204E => done(&[0]),
            0x0C35 => {}
            0x1001 => done(&[0, 8, 14, 0, 8, 0xFF, 0xFF, 1, 0]),
            0x1009 => done(&[&[0], &me.own.get()[..]].concat()),
            0x2002 => done(&[0, 251, 0, 10]),
            0x200F => done(&[0, 12]),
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
            // A phone encrypts, and the device is asked for the same key.
            0x2019 => {
                me.key.set(Some(settings[12..].try_into().unwrap()));
                if !me.deaf.get() {
                    status();
                }
                let ask = [&[4, 0x3E, 13, 5], &settings[..12]].concat();
                self.ends(settings[0]).1.give(&ask);
            }
            0x201A => {
                let connection = settings[0];
                let phone = self.ends(connection).0;
                if phone.vanishes.get() {
                    let number = usize::from(connection - CONNECTION) + 1;
                    let end = [connection, 0, 0x13];
                    self.air.controller(number).command([6, 4], &end);
                }
                if !phone.connected.get() {
                    // Unknown connection.
                    return done(&[2, connection, 0]);
                }
                done(&[0, connection, 0]);
                let right = phone.key.take() == Some(settings[2..].try_into().unwrap());
                let event = match (right, phone.encrypted.replace(right)) {
                    (true, true) => vec![4, 0x30, 3, 0, connection, 0],
                    (true, false) => vec![4, 0x08, 4, 0, connection, 0, 1],
                    (false, _) => vec![4, 0x08, 4, 6, connection, 0, 0],
                };
                if phone.is_slow.get() {
                    phone.held.replace(Some(event.clone()));
                } else {
                    me.give(&event);
                }
                if !phone.deaf.get() {
                    phone.give(&event);
                }
            }
            0x0406 => {
                status();
                let connection = settings[0];
                let (phone, peer) = self.ends(connection);
                if let Some(event) = phone.held.take() {
                    self.air.sides[0].give(&event);
                }
                if phone.connected.replace(false) {
                    let gone = |reason| [4, 0x05, 4, 0, connection, 0, reason];
                    me.give(&gone(0x16));
                    peer.give(&gone(settings[2]));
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
        let next = me.packets.borrow_mut().pop_front();
        next.map_or(Poll::Pending, Poll::Ready)
    }

    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>> {
        let takes_us = self.me().takes_us.get();
        if packet[0] == 2 && takes_us > 0 {
            let ready_at = Instant::from_micros(self.me().ready_at.get());
            if Instant::now() < ready_at {
                let _ = pin!(Timer::at(ready_at)).poll(cx);
                return Poll::Pending;
            }
            let next = Instant::now().as_micros() + takes_us;
            self.me().ready_at.set(next);
        }
        match packet {
            [1, low, high, _, settings @ ..] => self.command([*low, *high], settings),
            [2, connection, flags, ..] => {
                let mut packet = packet.to_vec();
                let starts = flags >> 4 & 3 == 0;
                packet[2] = if starts { 0x20 } else { *flags };
                self.me().give(&[4, 0x13, 5, 1, *connection, 0, 1, 0]);
                let (phone, peer) = self.ends(*connection);
                // The host answers a failed pairing by saying the same back. With two of it, that would
                // never end. A real phone says nothing.
                let failed = packet[5..].starts_with(&[2, 0, PAIRING, 0, 5]);
                if !phone.connected.get() || self.me != 0 && failed {
                    return Poll::Ready(Ok(()));
                }
                if let Some(change) = &*self.me().change.borrow() {
                    change(&mut packet);
                }
                if self.me == 0 && starts && packet[7] == VALUES {
                    phone.values.borrow_mut().push_back(packet[9..].into());
                } else if !(peer.deaf.get() && packet[7] == PAIRING) {
                    peer.give(&packet);
                }
            }
            _ => panic!("{packet:?}"),
        }
        Poll::Ready(Ok(()))
    }

    /// Not random, but different each time.
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused> {
        self.air.random.update(|n| n.wrapping_add(1));
        bytes.fill(self.air.random.get());
        Ok(())
    }
}
