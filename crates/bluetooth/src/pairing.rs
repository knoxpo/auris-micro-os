//! What a device has to watch over while phones pair and encrypt their connections.
//!
//! TrouBLE 0.7.0 has one place for all pairing, not one for each connection. What is left there from one
//! phone meets the next. Without this, a phone that comes back with a stored key while another one that has
//! paired is still connected ends the whole host, and so does a phone that encrypts its connection anew.
//! So here:
//!
//! - One phone pairs at a time, and only messages of that pairing reach the host.
//! - The host hears that a connection is encrypted only when nothing of another phone is in its way.
//! - The key that each connection really uses is written down. The host only knows which key it has now for
//!   the address of the phone, and anyone can claim an address.
//! - The host hears nothing of encryption for a connection that it is ending. That would end the host too.
//! - What it knows of a pairing is cleared before the connection ends, because it cannot always do so itself.
//!
//! It also has the list of connections, and ends those of phones that keep others waiting, see
//! [`packets`](crate::packets).

use core::cell::Cell;

use bt_hci::param::ConnHandle;
use embassy_time::{Duration, Instant};

use crate::{
    BEFORE_MESSAGE, COMMAND, DATA, EVENT, Error, USE_KEY, VALUES, continues, drop_message,
    packets::{CONFIRMS, Limits, MOST_WAITING, Message, Packets, wants_answer},
    refuse_pairing,
};

/// The most connections that a device can have.
pub const MOST_CONNECTIONS: usize = 4;

/// How long a whole pairing may take, because it keeps all other phones out. The host gives up when nothing
/// comes for 30 seconds. So there is time for a person who has to agree on the phone.
const LONGEST_PAIRING: Duration = Duration::from_secs(31);

/// The host has no more room for a message.
const LONGEST_MESSAGE: usize = 255;

/// The channel for pairing.
const PAIRING: [u8; 2] = [6, 0];
/// The channel for settings of the connection.
const SETTINGS: [u8; 2] = [5, 0];
// Its messages.
const REQUEST: u8 = 0x01;
const RANDOM: u8 = 0x04;
const FAILED: u8 = 0x05;
const IDENTITY_KEY: u8 = 0x08;
const IDENTITY_ADDRESS: u8 = 0x09;
const PUBLIC_KEY: u8 = 0x0C;
const CHECK: u8 = 0x0D;
const KEY_PRESSED: u8 = 0x0E;

/// The command with which the host ends a connection.
const DISCONNECT: [u8; 2] = 0x0406_u16.to_le_bytes();
// Events.
const DISCONNECTED: u8 = 0x05;
const ENCRYPTED: u8 = 0x08;
const ENCRYPTED_AGAIN: u8 = 0x30;
pub(crate) const LE: u8 = 0x3E;
pub(crate) const CONNECTED: u8 = 1;
/// The same, with the address that the phone shows.
pub(crate) const CONNECTED_LONGER: u8 = 10;
const ASKS_FOR_KEY: u8 = 5;

pub(crate) type Handle = [u8; 2];

/// The address that a phone says is really its own, at the end of its pairing.
#[derive(Clone, Copy)]
pub struct Claim {
    pub connection: ConnHandle,
    /// Not one that the maker of the phone has bought.
    pub is_random: bool,
    pub address: [u8; 6],
    /// With this key, changing addresses can be told to be of this phone. All zero if there is none.
    pub resolving_key: [u8; 16],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Messages,
    /// The device has sent its last check, so the phone may encrypt now.
    Encrypts,
    /// The phone still tells its address.
    Identity,
}

#[derive(Clone, Copy)]
struct Running {
    connection: Handle,
    until: Instant,
    step: Step,
    tells_identity: bool,
    resolving_key: [u8; 16],
}

/// What is known of a connection, from its beginning to its end.
#[derive(Clone, Copy)]
struct Here {
    connection: Handle,
    key: Option<[u8; 16]>,
    is_encrypted: bool,
    /// How much the host still waits for until the last message is whole.
    missing: u16,
    /// The host hears that it is encrypted when that message is whole.
    waits: bool,
    /// The program has it, or had it.
    served: bool,
    /// It has to end.
    ends: bool,
    /// The host is ending it.
    gone: bool,
    packets: Packets,
    /// It ends because of its packets.
    is_stuck: bool,
    /// The phone has confirmed something, and the program has not asked for that yet.
    confirms: bool,
    /// When the phone last sent data or took a packet, as far as the host has read that.
    heard: Instant,
}

/// A connection that has to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub connection: ConnHandle,
    /// The phone took no packets, or asked too much without taking the answers.
    pub is_stuck: bool,
}

/// When a phone was last heard. See [`Hci::heard`](crate::Hci::heard).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    pub at: Instant,
    /// The connection has ended, so this does not change any more.
    pub is_over: bool,
}

/// What becomes of a packet for a phone.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Free,
    /// The connection is ending, so nobody needs the packet.
    NotNeeded,
    /// Not before the controller has sent another packet, of any phone.
    Later,
}

/// A short packet that the host still gets, with its length.
type Later = ([u8; 17], usize);

pub(crate) struct Pairing {
    running: Cell<Option<Running>>,
    connections: [Cell<Option<Here>>; MOST_CONNECTIONS],
    limits: Cell<Limits>,
    /// How many packets the driver may still have from before the last phone was found to be late.
    waiting: Cell<u8>,
    /// Which connection was pairing at the last turn of the program.
    paired_before: Cell<Option<Handle>>,
    /// An event about encryption, and whether it is on now. It waits until the program had a turn.
    encryption: Cell<Option<(Handle, bool)>>,
    later: Cell<[Option<Later>; 2]>,
    claim: Cell<Option<Claim>>,
    asks: Cell<bool>,
    pause: Cell<bool>,
    /// The connection that ended last, and when its phone was last heard.
    ended: Cell<Option<(Handle, Instant)>>,
}

/// What happens to a packet.
#[derive(PartialEq, Eq)]
pub(crate) enum Go {
    /// The host gets it as it is now.
    On,
    /// The host does not get it, or later.
    Not,
}

impl Pairing {
    pub const fn new() -> Self {
        Self {
            running: Cell::new(None),
            connections: [const { Cell::new(None) }; MOST_CONNECTIONS],
            limits: Cell::new(Limits {
                phones: 1,
                unread: 1,
                places: 0,
            }),
            waiting: Cell::new(0),
            paired_before: Cell::new(None),
            encryption: Cell::new(None),
            later: Cell::new([None; 2]),
            claim: Cell::new(None),
            asks: Cell::new(false),
            pause: Cell::new(false),
            ended: Cell::new(None),
        }
    }

    pub fn reset(&self) {
        self.running.set(None);
        self.connections.iter().for_each(|place| place.set(None));
        self.encryption.set(None);
        self.later.set([None; 2]);
        self.claim.set(None);
        self.pause.set(false);
        self.ended.set(None);
    }

    fn here(&self, connection: Handle) -> Option<Here> {
        let mut all = self.connections.iter().filter_map(Cell::get);
        all.find(|here| here.connection == connection)
    }

    fn change(&self, connection: Handle, change: impl FnOnce(&mut Here)) {
        let is_it = |place: &&Cell<Option<Here>>| {
            place
                .get()
                .is_some_and(|here| here.connection == connection)
        };
        let place = self.connections.iter().find(is_it);
        if let Some((place, mut here)) = place.and_then(|place| Some((place, place.get()?))) {
            change(&mut here);
            place.set(Some(here));
        }
    }

    pub fn connected(&self, low: u8, high: u8) {
        let connection = handle(low, high);
        self.disconnected(connection);
        let free = self.connections.iter().find(|place| place.get().is_none());
        // The controller never has more connections than there are places.
        if let Some(free) = free {
            free.set(Some(Here {
                connection,
                key: None,
                is_encrypted: false,
                missing: 0,
                waits: false,
                served: false,
                ends: false,
                gone: false,
                packets: Packets::NONE,
                is_stuck: false,
                confirms: false,
                heard: Instant::now(),
            }));
        }
    }

    fn disconnected(&self, connection: Handle) {
        for place in &self.connections {
            if let Some(here) = take_if(place, |here| here.connection == connection) {
                self.ended.set(Some((connection, here.heard)));
            }
        }
    }

    pub fn heard(&self, connection: Handle) -> Option<Heard> {
        let here = self.here(connection).map(|here| Heard {
            at: here.heard,
            is_over: false,
        });
        here.or_else(|| {
            let ended = self.ended.get().filter(|ended| ended.0 == connection);
            ended.map(|(_, at)| Heard { at, is_over: true })
        })
    }

    /// The program has to do something first.
    pub fn is_stopped(&self) -> bool {
        self.claim.get().is_some() || self.next_end().is_some()
    }

    /// The other tasks get a turn before the next packet.
    pub fn take_pause(&self) -> bool {
        self.pause.take()
    }

    /// Something that the host gets before the next packet of the controller.
    pub fn take_later(&self) -> Option<Later> {
        if let Some((connection, is_on)) = self.encryption.take() {
            self.encrypted(connection, is_on);
        }
        loop {
            let [first, second] = self.later.get();
            self.later.set([second, None]);
            let (packet, _) = first?;
            // Two that belong together come without a turn between them.
            self.pause.set(second.is_none());
            match packet {
                [EVENT, ENCRYPTED, _, _, low, high, ..]
                    if self.here(handle(low, high)).is_none_or(|here| here.gone) => {}
                [EVENT, DISCONNECTED, _, _, low, high, ..] => {
                    self.disconnected(handle(low, high));
                    return first;
                }
                _ => return first,
            }
        }
    }

    fn add_later(&self, packet: &[u8]) {
        let mut bytes = [0; 17];
        bytes[..packet.len()].copy_from_slice(packet);
        let mut later = self.later.get();
        // At most two at once: nothing more is read before they are gone.
        if let Some(free) = later.iter_mut().find(|l| l.is_none()) {
            *free = Some((bytes, packet.len()));
        }
        self.later.set(later);
    }

    /// Says that a connection is encrypted, or that this has failed.
    fn say_encrypted(&self, [low, high]: Handle, is_on: bool) {
        // "PIN or key missing". For the host, all errors are the same.
        let status = if is_on { 0 } else { 6 };
        self.add_later(&[EVENT, ENCRYPTED, 4, status, low, high, is_on.into()]);
    }

    /// Adds a message for pairing, as if the phone had sent it.
    fn say(&self, connection: Handle, message: &[u8]) {
        let length = message.len() as u8;
        let [low, high] = connection;
        let before = [
            DATA,
            low,
            high | 0x20,
            length + 4,
            0,
            length,
            0,
            PAIRING[0],
            PAIRING[1],
        ];
        let mut packet = [0; 17];
        packet[..BEFORE_MESSAGE].copy_from_slice(&before);
        packet[BEFORE_MESSAGE..][..message.len()].copy_from_slice(message);
        self.add_later(&packet[..BEFORE_MESSAGE + message.len()]);
    }

    /// Ends the pairing in the host. It tells the phone, and the connection goes on.
    fn fail(&self, connection: Handle) -> Go {
        const UNSPECIFIED: u8 = 8;
        self.running.set(None);
        self.say(connection, &[FAILED, UNSPECIFIED]);
        self.pause.set(true);
        Go::Not
    }

    /// Ends the pairing in the host if this connection has one, because the connection ends too. With a
    /// changing address, the host would keep it, and mix it up with that of the next phone. A message could not
    /// do this while another one is not whole.
    fn forget(&self, connection: Handle) -> bool {
        let is_mine = |running: &Running| running.connection == connection;
        let was_there = take_if(&self.running, is_mine).is_some();
        if was_there {
            take_if(&self.claim, |claim| claim.connection == outside(connection));
            self.say_encrypted(connection, false);
            self.pause.set(true);
        }
        was_there
    }

    /// The connection has to end. [`Self::take_end`] gives it to the program.
    fn end(&self, connection: Handle) -> Go {
        self.forget(connection);
        self.change(connection, |here| here.ends = true);
        Go::Not
    }

    /// The connection that has to end next. The host first hears that its pairing has failed.
    fn next_end(&self) -> Option<Handle> {
        if self.later.get()[0].is_some() {
            return None;
        }
        let mut all = self.connections.iter().filter_map(Cell::get);
        let here = all.find(|here| here.ends && here.served && !here.gone);
        here.map(|here| here.connection)
    }

    pub fn take_end(&self) -> Option<End> {
        let connection = self.next_end()?;
        self.change(connection, |here| here.gone = true);
        Some(End {
            connection: outside(connection),
            is_stuck: self.here(connection).is_some_and(|here| here.is_stuck),
        })
    }

    pub fn change_limits(&self, change: impl FnOnce(&mut Limits)) {
        let mut limits = self.limits.get();
        change(&mut limits);
        self.limits.set(limits);
    }

    /// The same, for a phone that keeps others waiting.
    pub fn end_stuck(&self, connection: Handle) {
        self.change(connection, |here| here.is_stuck = true);
        self.end(connection);
    }

    /// Nothing more is sent to a phone whose connection is ending.
    fn stays(&self, connection: Handle) -> Option<Here> {
        let here = self.here(connection);
        here.filter(|here| !here.ends && !here.gone)
    }

    /// Whether the program can send this phone one more message, if the queue of the host `takes_more`. Also true
    /// if it is of no use any more.
    pub fn has_room(&self, connection: Handle, is_answer: bool, takes_more: bool) -> bool {
        let is_pairing = self.is_pairing(connection);
        let limits = self.limits.get();
        let has_room = |here: Here| here.packets.has_room(&limits, is_answer, is_pairing);
        let here = self.stays(connection);
        here.is_none_or(|here| takes_more && has_room(here))
    }

    fn is_pairing(&self, connection: Handle) -> bool {
        let running = self.running.get();
        running.is_some_and(|running| running.connection == connection)
    }

    pub fn is_queued(&self, connection: Handle) {
        self.change(connection, |here| here.packets.is_queued = true);
    }

    /// The host has passed on all that the program had sent. Says whether a phone may have more room now, because
    /// there was anything, or because a pairing is over.
    pub fn queue_is_empty(&self) -> bool {
        let pairs = self.running.get().map(|running| running.connection);
        let mut had_some = self.paired_before.replace(pairs) != pairs;
        for here in self.connections.iter().filter_map(Cell::get) {
            had_some |= here.packets.is_queued;
            self.change(here.connection, |here| here.packets.is_queued = false);
        }
        had_some
    }

    pub fn read(&self, connection: Handle, was_last: bool) {
        self.change(connection, |here| here.packets.read(was_last));
    }

    /// The host has a packet of data for this phone. If the phone already has its share, it ends: the program
    /// stops before that, and leaves enough for what the host sends by itself to a good phone. That is one answer
    /// at a time, or two packets for the key of a phone that pairs.
    pub fn place(&self, connection: Handle) -> Place {
        let Some(here) = self.stays(connection) else {
            return Place::NotNeeded;
        };
        let limits = self.limits.get();
        if here.packets.is_full(&limits) {
            self.end_stuck(connection);
            return Place::NotNeeded;
        }
        // Only a controller with very few places can be full before.
        let all = self.connections.iter().filter_map(Cell::get);
        let held: u32 = all.map(|here| u32::from(here.packets.held)).sum();
        match held < limits.places.max(1).into() {
            true => Place::Free,
            false => Place::Later,
        }
    }

    pub fn has_place(&self, connection: Handle, now: Instant) {
        self.change(connection, |here| here.packets.add(now));
    }

    /// The controller says how many packets the phones have taken.
    pub fn taken(&self, packet: &[u8], now: Instant) {
        let (entries, _) = packet.get(4..).unwrap_or_default().as_chunks();
        for &[low, high, a, b] in entries {
            let count = u16::from_le_bytes([a, b]);
            self.change(handle(low, high), |here| {
                here.packets.taken(count, now);
                if count > 0 {
                    here.heard = now;
                }
            });
        }
    }

    /// Whether the phone has confirmed something since the last time.
    pub fn take_confirmation(&self, connection: Handle) -> bool {
        let mut had_one = false;
        self.change(connection, |here| {
            had_one = core::mem::take(&mut here.confirms);
        });
        had_one
    }

    /// Counts a message about values for the program, and drops it if there are too many.
    pub fn arrives(&self, packet: &mut [u8]) -> Go {
        if continues(packet) || packet.get(7..BEFORE_MESSAGE) != Some(&VALUES) {
            return Go::On;
        }
        if packet.get(BEFORE_MESSAGE) == Some(&CONFIRMS) {
            self.change(handle(packet[1], packet[2]), |here| here.confirms = true);
        }
        let Some(wants_answer) = packet
            .get(BEFORE_MESSAGE)
            .and_then(|kind| wants_answer(*kind))
        else {
            return Go::On;
        };
        let connection = handle(packet[1], packet[2]);
        let mut message = Message::Passes;
        self.change(connection, |here| {
            message = here.packets.arrives(wants_answer, &self.limits.get());
        });
        match message {
            Message::Passes => {}
            Message::Lost => drop_message(packet),
            Message::TooMany => {
                self.end_stuck(connection);
                return Go::Not;
            }
        }
        Go::On
    }

    /// Ends it if it is pairing. The host has to keep it until [`Self::take_end`] gives it.
    pub fn give_up(&self, connection: ConnHandle) -> bool {
        let is_pairing = self.connection() == Some(connection);
        if is_pairing {
            self.end(connection.raw().to_le_bytes());
        }
        is_pairing
    }

    pub fn served(&self, connection: ConnHandle) {
        self.change(connection.raw().to_le_bytes(), |here| here.served = true);
    }

    /// Looks which connections the host still has, and ends a pairing that takes too long and phones that take
    /// nothing. The program may have kept the host from reading that a phone has taken something. So such a phone
    /// ends only after the host has read what was there. Says whether there is something to do.
    pub fn look(&self, now: Instant, is_connected: impl Fn(ConnHandle) -> bool) -> bool {
        let mut has_news = false;
        for place in &self.connections {
            let Some(mut here) = place.get() else {
                continue;
            };
            if is_connected(outside(here.connection)) {
                here.served = true;
            } else if here.served {
                here.gone = true;
            }
            let until = self.takes_until(&here);
            let is_late = until.is_some_and(|until| now >= until);
            let was_late = here.packets.is_late;
            here.packets.is_late = is_late;
            place.set(Some(here));
            if is_late && !was_late {
                self.waiting.set(MOST_WAITING);
                has_news = true;
            } else if is_late && self.waiting.get() == 0 {
                self.end_stuck(here.connection);
                has_news = true;
            }
        }
        let late = self.running.get().filter(|running| now >= running.until);
        if let Some(late) = late {
            self.end(late.connection);
        }
        late.is_some() || has_news
    }

    /// The driver has given the host a packet, or it `was_last` and there is none.
    pub fn has_read(&self, was_last: bool) {
        self.waiting.update(|waiting| match was_last {
            true => 0,
            false => waiting.saturating_sub(1),
        });
    }

    /// When a connection ends if its phone takes nothing before.
    fn takes_until(&self, here: &Here) -> Option<Instant> {
        let stays = !here.ends && !here.gone;
        here.packets.until().filter(|_| stays)
    }

    pub fn until(&self) -> Option<Instant> {
        let all = self.connections.iter().filter_map(Cell::get);
        let pairing = self.running.get().map(|running| running.until);
        // A late one does not wait for a time, but for the reader. After that, `look` comes anyway.
        let in_time = all.filter(|here| !here.packets.is_late);
        in_time
            .filter_map(|here| self.takes_until(&here))
            .chain(pairing)
            .min()
    }

    /// Data from a phone.
    pub fn data(&self, packet: &mut [u8], now: Instant, is_open: bool) -> Go {
        let connection = handle(packet[1], packet[2]);
        self.change(connection, |here| here.heard = now);
        let Some(here) = self.stays(connection) else {
            return Go::Not;
        };
        if continues(packet) {
            // The host disconnects a phone for the rest of a message whose start it did not take.
            return if here.missing > 0 { Go::On } else { Go::Not };
        }
        if here.missing > 0 {
            // The last message will never be whole. The host would disconnect the phone by itself, but keep its
            // pairing.
            return self.end(connection);
        }
        let Some(&[a, b, ref channel @ ..]) = packet.get(5..BEFORE_MESSAGE) else {
            return Go::On;
        };
        let length = usize::from(u16::from_le_bytes([a, b]));
        if length > LONGEST_MESSAGE {
            drop_message(packet);
            return Go::On;
        }
        // The host would answer each of many signals in one message, and fill its queue for all phones with that.
        // Bluetooth LE allows only one.
        if channel == SETTINGS && !is_one_signal(&packet[BEFORE_MESSAGE..], length) {
            drop_message(packet);
            return Go::On;
        }
        if channel != PAIRING {
            return Go::On;
        }
        let running = self.running.get();
        let mine = running.filter(|running| running.connection == connection);
        let whole = packet.len() == BEFORE_MESSAGE + length;
        match (mine, &packet[BEFORE_MESSAGE..]) {
            (None, &[REQUEST, _, _, _, _, gives, _]) if whole => {
                if running.is_some() || !is_open {
                    refuse_pairing(packet);
                    return Go::On;
                }
                self.running.set(Some(Running {
                    connection,
                    until: now + LONGEST_PAIRING,
                    step: Step::Messages,
                    tells_identity: gives & 2 != 0,
                    resolving_key: [0; 16],
                }));
            }
            // Any message makes the host start to pair, but only a request leads anywhere.
            (None, _) => drop_message(packet),
            (Some(_), &[PUBLIC_KEY, ..]) if length == 65 => {}
            (Some(_), &[RANDOM | CHECK, ..]) if whole && length == 17 => {}
            (Some(_), &[FAILED, _]) if whole => self.running.set(None),
            (Some(mine), [IDENTITY_KEY, key @ ..]) if whole && length == 17 => {
                let mut resolving_key = [0; 16];
                resolving_key.copy_from_slice(key);
                self.running.set(Some(Running {
                    resolving_key,
                    ..mine
                }));
            }
            (Some(mine), &[IDENTITY_ADDRESS, kind, a, b, c, d, e, f]) if whole => {
                if mine.step == Step::Identity && self.asks.get() {
                    self.claim.set(Some(Claim {
                        connection: outside(connection),
                        is_random: kind != 0,
                        address: [a, b, c, d, e, f],
                        resolving_key: mine.resolving_key,
                    }));
                    return Go::Not;
                }
                self.running.set(None);
            }
            // Nothing that belongs here, or only a part of a short message. The host would put the parts
            // together, and nobody would ask about the address in them. The host has to see the start of
            // it, because the rest follows.
            (Some(_), _) => {
                drop_message(packet);
                self.fail(connection);
            }
        }
        Go::On
    }

    /// The host gets this data now.
    pub fn passes(&self, packet: &[u8]) {
        let connection = handle(packet[1], packet[2]);
        let missing = match (packet, packet.get(7..BEFORE_MESSAGE)) {
            (packet, _) if continues(packet) => {
                let Some(here) = self.here(connection) else {
                    return;
                };
                here.missing.saturating_sub(packet.len() as u16 - 5)
            }
            (&[_, _, _, _, _, low, high, ..], Some(channel))
                if [VALUES, SETTINGS, PAIRING].iter().any(|c| channel == c) =>
            {
                let here = (packet.len() - BEFORE_MESSAGE) as u16;
                u16::from_le_bytes([low, high]).saturating_sub(here)
            }
            _ => 0,
        };
        self.change(connection, |here| {
            here.missing = missing;
            if missing == 0 && here.waits {
                here.waits = false;
                self.ask_for_a_turn(connection, true);
            }
        });
    }

    /// The host may be ending this connection already, for example because the program has dropped the phone.
    /// Only the program can tell, in its turn.
    fn ask_for_a_turn(&self, connection: Handle, is_on: bool) {
        self.encryption.set(Some((connection, is_on)));
        self.pause.set(true);
    }

    /// An event of the controller.
    pub fn event(&self, packet: &[u8]) -> Go {
        match *packet {
            [EVENT, LE, _, CONNECTED | CONNECTED_LONGER, 0, low, high, ..] => {
                self.connected(low, high);
                Go::On
            }
            // The host has three places for what it does about keys, and ends if they are full. So it
            // gets the time to empty them.
            [EVENT, LE, _, ASKS_FOR_KEY, ..] if packet.len() == 16 => {
                self.add_later(packet);
                self.pause.set(true);
                Go::Not
            }
            [EVENT, ENCRYPTED, _, status, low, high, is_on, ..] => {
                self.ask_for_a_turn(handle(low, high), status == 0 && is_on != 0);
                Go::Not
            }
            [EVENT, ENCRYPTED_AGAIN, _, status, low, high, ..] => {
                self.ask_for_a_turn(handle(low, high), status == 0);
                Go::Not
            }
            [EVENT, DISCONNECTED, _, 0, low, high, ..] => {
                let connection = handle(low, high);
                if self.forget(connection) {
                    self.add_later(packet);
                    return Go::Not;
                }
                self.disconnected(connection);
                self.pause.set(true);
                Go::On
            }
            _ => Go::On,
        }
    }

    /// Decides what the host hears about encryption.
    fn encrypted(&self, connection: Handle, is_on: bool) {
        let Some(here) = self.stays(connection) else {
            return;
        };
        match self.running.get() {
            Some(running) if running.connection == connection => {
                if running.step != Step::Encrypts {
                    self.end(connection);
                    return;
                }
                let goes_on = is_on && running.tells_identity;
                self.running.set(goes_on.then_some(Running {
                    step: Step::Identity,
                    ..running
                }));
            }
            // It comes back in the middle of the pairing of another phone. The host cannot do both, and the
            // one that knows the device can easily try again.
            Some(_) => {
                if is_on {
                    self.end(connection);
                }
                return;
            }
            // The connection was not encrypted before, and stays so. If it was, it ends by itself.
            None if !is_on => return,
            // The host could not take the message below, and would disconnect the phone.
            None if here.missing > 0 => {
                self.change(connection, |here| here.waits = true);
                return;
            }
            // This message means nothing here. But after it, the host has forgotten the pairing of others, and
            // looks for the stored key.
            None => self.say(connection, &[KEY_PRESSED, 0]),
        }
        self.say_encrypted(connection, is_on);
        self.change(connection, |here| here.is_encrypted = is_on);
    }

    /// What the host sends.
    pub fn sent(&self, packet: &[u8]) {
        match *packet {
            [COMMAND, a, b, _, low, high, ref key @ ..] if [a, b] == USE_KEY => {
                let Ok(key) = key.try_into() else { return };
                self.change(handle(low, high), |here| {
                    here.key = Some(key);
                    here.is_encrypted = false;
                });
            }
            // Also if it has no place for a new one.
            [COMMAND, a, b, _, low, high, ..] if [a, b] == DISCONNECT => {
                self.change(handle(low, high), |here| here.gone = true);
            }
            [DATA, low, high, _, _, _, _, a, b, kind, ..]
                if [a, b] == PAIRING && !continues(packet) =>
            {
                let Some(running) = self.running.get() else {
                    return;
                };
                if running.connection != handle(low, high) {
                    return;
                }
                match kind {
                    CHECK => {
                        let step = Step::Encrypts;
                        self.running.set(Some(Running { step, ..running }));
                    }
                    FAILED => self.running.set(None),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn ask_about_claims(&self) {
        self.asks.set(true);
    }

    pub fn claim(&self) -> Option<Claim> {
        self.claim.get()
    }

    pub fn answer_claim(&self, is_true: bool) {
        let Some(claim) = self.claim.take() else {
            return;
        };
        let connection = claim.connection.raw().to_le_bytes();
        if !is_true {
            self.fail(connection);
            return;
        }
        self.running.set(None);
        let mut message = [0; 8];
        message[..2].copy_from_slice(&[IDENTITY_ADDRESS, claim.is_random.into()]);
        message[2..].copy_from_slice(&claim.address);
        self.say(connection, &message);
        self.pause.set(true);
    }

    pub fn connection(&self) -> Option<ConnHandle> {
        self.running
            .get()
            .map(|running| outside(running.connection))
    }

    pub fn key_of(&self, connection: ConnHandle) -> Option<[u8; 16]> {
        if self.connection() == Some(connection) {
            return None;
        }
        let here = self.here(connection.raw().to_le_bytes())?;
        here.key.filter(|_| here.is_encrypted)
    }

    pub fn uses(&self, key: &[u8; 16]) -> bool {
        let mut all = self.connections.iter().filter_map(Cell::get);
        all.any(|here| here.key.as_ref() == Some(key))
    }
}

fn take_if<T: Copy>(cell: &Cell<Option<T>>, is_it: impl FnOnce(&T) -> bool) -> Option<T> {
    let found = cell.get().filter(is_it);
    if found.is_some() {
        cell.set(None);
    }
    found
}

/// Whether a message about settings, with this whole length, has exactly one signal. `start` is what its first
/// packet has of it.
fn is_one_signal(start: &[u8], length: usize) -> bool {
    match *start {
        [_, _, low, high, ..] => length == 4 + usize::from(u16::from_le_bytes([low, high])),
        // No controller cuts it that short without need.
        _ => false,
    }
}

pub(crate) fn handle(low: u8, high: u8) -> Handle {
    [low, high & 0x0F]
}

fn outside(connection: Handle) -> ConnHandle {
    ConnHandle::new(u16::from_le_bytes(connection))
}

/// Makes the longer event for a new connection out of the short one. It has a place for the changing address
/// that the phone shows. The host replaces that by the real one if it knows the phone, but has to calculate
/// with the one that was shown when the phone pairs anew.
pub(crate) fn with_shown_address(short: &[u8], to: &mut [u8]) -> Result<usize, Error> {
    let (
        &[
            _,
            _,
            _,
            _,
            status,
            low,
            high,
            role,
            kind,
            a,
            b,
            c,
            d,
            e,
            f,
            ref rest @ ..,
        ],
        Some(to),
    ) = (short, to.get_mut(..short.len() + 12))
    else {
        return Err(Error::Packet);
    };
    let address = [a, b, c, d, e, f];
    let start = [
        EVENT,
        LE,
        31,
        CONNECTED_LONGER,
        status,
        low,
        high,
        role,
        kind,
    ];
    to[..9].copy_from_slice(&start);
    to[9..15].copy_from_slice(&address);
    // The device shows its real address.
    to[15..21].fill(0);
    to[21..27].fill(0);
    to[27..].copy_from_slice(rest);
    add_shown_address(to);
    Ok(to.len())
}

/// The same for a controller that sends the longer event itself. The one of the ESP32 leaves that place empty
/// if it did not find out whose address it is, and the host may still know it.
pub(crate) fn add_shown_address(longer: &mut [u8]) {
    let changes = longer[8] == 1 && longer[14] >> 6 == 1;
    if changes && longer[21..27] == [0; 6] {
        longer.copy_within(9..15, 21);
    }
}
