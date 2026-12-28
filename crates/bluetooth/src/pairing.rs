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

use core::cell::Cell;

use bt_hci::param::ConnHandle;
use embassy_time::{Duration, Instant};

use crate::{BEFORE_MESSAGE, COMMAND, DATA, EVENT, Error, continues, drop_message, refuse_pairing};

/// For how many connections the key is written down.
pub const KEYS_IN_USE: usize = 4;

/// The host gives up when nothing comes for 30 seconds. By then, it surely has.
const LONGEST_PAUSE: Duration = Duration::from_secs(31);

/// The channel for pairing.
const PAIRING: [u8; 2] = [6, 0];
// Its messages.
const REQUEST: u8 = 0x01;
const RANDOM: u8 = 0x04;
const FAILED: u8 = 0x05;
const IDENTITY_KEY: u8 = 0x08;
const IDENTITY_ADDRESS: u8 = 0x09;
const PUBLIC_KEY: u8 = 0x0C;
const CHECK: u8 = 0x0D;
const KEY_PRESSED: u8 = 0x0E;

/// The command with which the host gives the controller a key.
const USE_KEY: [u8; 2] = 0x201A_u16.to_le_bytes();
// Events.
const DISCONNECTED: u8 = 0x05;
const ENCRYPTED: u8 = 0x08;
const ENCRYPTED_AGAIN: u8 = 0x30;
pub(crate) const LE: u8 = 0x3E;
pub(crate) const CONNECTED: u8 = 1;
const ASKS_FOR_KEY: u8 = 5;

type Handle = [u8; 2];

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

#[derive(Clone, Copy)]
struct Used {
    connection: Handle,
    key: [u8; 16],
    is_encrypted: bool,
}

/// A short packet that the host still gets, with its length.
type Later = ([u8; 17], usize);

pub(crate) struct Pairing {
    running: Cell<Option<Running>>,
    used: [Cell<Option<Used>>; KEYS_IN_USE],
    later: Cell<[Option<Later>; 2]>,
    claim: Cell<Option<Claim>>,
    asks: Cell<bool>,
    end: Cell<Option<Handle>>,
    pause: Cell<bool>,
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
            used: [const { Cell::new(None) }; KEYS_IN_USE],
            later: Cell::new([None; 2]),
            claim: Cell::new(None),
            asks: Cell::new(false),
            end: Cell::new(None),
            pause: Cell::new(false),
        }
    }

    pub fn reset(&self) {
        self.running.set(None);
        self.used.iter().for_each(|used| used.set(None));
        self.later.set([None; 2]);
        self.claim.set(None);
        self.end.set(None);
        self.pause.set(false);
    }

    /// The program has to answer first.
    pub fn is_stopped(&self) -> bool {
        self.claim.get().is_some() || self.end.get().is_some()
    }

    /// The other tasks get a turn before the next packet.
    pub fn take_pause(&self) -> bool {
        self.pause.take()
    }

    pub fn take_later(&self) -> Option<Later> {
        let [first, second] = self.later.get();
        self.later.set([second, None]);
        let is_end = |(packet, _): &Later| packet[..2] == [EVENT, DISCONNECTED];
        self.pause
            .set(second.is_some() || first.as_ref().is_some_and(is_end));
        first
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
        self.pause.set(true);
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

    /// Ends the pairing in the host. It tells the phone.
    fn fail(&self, connection: Handle) -> Go {
        const UNSPECIFIED: u8 = 8;
        self.running.set(None);
        self.say(connection, &[FAILED, UNSPECIFIED]);
        Go::Not
    }

    /// The host takes no more messages for pairing from a phone that was silent for too long, but cannot
    /// cope with the rest. So its connection has to end.
    fn expire(&self, now: Instant) {
        if let Some(late) = take_if(&self.running, |running| now >= running.until) {
            self.end.set(Some(late.connection));
        }
    }

    /// Data from a phone.
    pub fn data(&self, packet: &mut [u8], now: Instant, is_open: bool) -> Go {
        if continues(packet) || packet.get(7..BEFORE_MESSAGE) != Some(&PAIRING) {
            return Go::On;
        }
        let connection = handle(packet[1], packet[2]);
        let length = usize::from(u16::from_le_bytes([packet[5], packet[6]]));
        self.expire(now);
        let running = self.running.get();
        let mine = running.filter(|running| running.connection == connection);
        let whole = packet.len() == BEFORE_MESSAGE + length;
        let next = |running| {
            Some(Running {
                until: now + LONGEST_PAUSE,
                ..running
            })
        };
        match (mine, &packet[BEFORE_MESSAGE..]) {
            (None, &[REQUEST, _, _, _, _, gives, _]) if whole => {
                if running.is_some() || !is_open {
                    refuse_pairing(packet);
                    return Go::On;
                }
                self.running.set(Some(Running {
                    connection,
                    until: now + LONGEST_PAUSE,
                    step: Step::Messages,
                    tells_identity: gives & 2 != 0,
                    resolving_key: [0; 16],
                }));
            }
            // Any message makes the host start to pair, but only a request leads anywhere.
            (None, _) => drop_message(packet),
            (Some(mine), &[PUBLIC_KEY, ..]) if length == 65 => self.running.set(next(mine)),
            (Some(mine), &[RANDOM | CHECK, ..]) if whole && length == 17 => {
                self.running.set(next(mine));
            }
            (Some(_), &[FAILED, _]) if whole => self.running.set(None),
            (Some(mine), [IDENTITY_KEY, key @ ..]) if whole && length == 17 => {
                let mut resolving_key = [0; 16];
                resolving_key.copy_from_slice(key);
                self.running.set(next(Running {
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

    /// An event of the controller.
    pub fn event(&self, packet: &mut [u8], now: Instant) -> Go {
        match *packet {
            // The host has three places for what it does about keys, and ends if they are full. So it
            // gets the time to empty them.
            [EVENT, LE, _, ASKS_FOR_KEY, ..] if packet.len() == 16 => {
                self.add_later(packet);
                Go::Not
            }
            [EVENT, ENCRYPTED, _, status, low, high, is_on, ..] => {
                let good = status == 0 && is_on != 0;
                // As a failure, the host can cope with it.
                packet[3] = if good { 0 } else { status.max(6) };
                self.encrypted(packet, handle(low, high), good, now)
            }
            [EVENT, ENCRYPTED_AGAIN, _, status, low, high, ..] => {
                self.encrypted(packet, handle(low, high), status == 0, now)
            }
            [EVENT, DISCONNECTED, _, 0, low, high, ..] => {
                let connection = handle(low, high);
                for used in &self.used {
                    take_if(used, |used| used.connection == connection);
                }
                let is_mine = |running: &Running| running.connection == connection;
                if take_if(&self.running, is_mine).is_none() {
                    self.pause.set(true);
                    return Go::On;
                }
                // The host does not always notice by itself that this ends the pairing too.
                self.fail(connection);
                self.add_later(packet);
                Go::Not
            }
            _ => Go::On,
        }
    }

    fn encrypted(&self, packet: &[u8], connection: Handle, good: bool, now: Instant) -> Go {
        self.expire(now);
        if self.end.get() == Some(connection) {
            return Go::Not;
        }
        let running = self.running.get();
        match running {
            Some(running) if running.connection == connection => {
                if running.step != Step::Encrypts {
                    self.end.set(Some(connection));
                    return Go::Not;
                }
                let goes_on = good && running.tells_identity;
                self.running.set(goes_on.then_some(Running {
                    until: now + LONGEST_PAUSE,
                    step: Step::Identity,
                    ..running
                }));
            }
            // It comes back in the middle of the pairing of another phone. The host cannot do both, and the
            // one that knows the device can easily try again.
            Some(_) => {
                if good {
                    self.end.set(Some(connection));
                }
                return Go::Not;
            }
            // The connection was not encrypted before, and stays so. If it was, it ends by itself.
            None if !good => return Go::Not,
            None => {
                // This message means nothing here. But after it, the host has forgotten the pairing of
                // others, and looks for the stored key.
                self.say(connection, &[KEY_PRESSED, 0]);
                self.add_later(packet);
            }
        }
        for used in &self.used {
            if let Some(mut now) = used.get()
                && now.connection == connection
            {
                now.is_encrypted = good;
                used.set(Some(now));
            }
        }
        match running {
            Some(_) => Go::On,
            None => Go::Not,
        }
    }

    /// What the host sends.
    pub fn sent(&self, packet: &[u8]) {
        match *packet {
            [COMMAND, a, b, _, low, high, ref key @ ..] if [a, b] == USE_KEY => {
                let Ok(key) = key.try_into() else { return };
                let connection = handle(low, high);
                let is_mine = |used: Option<Used>| used.is_some_and(|u| u.connection == connection);
                let place = self.used.iter().find(|used| is_mine(used.get()));
                let free = || self.used.iter().find(|used| used.get().is_none());
                if let Some(place) = place.or_else(free) {
                    place.set(Some(Used {
                        connection,
                        key,
                        is_encrypted: false,
                    }));
                }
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
    }

    pub fn take_end(&self) -> Option<ConnHandle> {
        self.end.take().map(outside)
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
        let used = self.used.iter().filter_map(Cell::get);
        let connection = connection.raw().to_le_bytes();
        let mut mine = used.filter(|used| used.is_encrypted && used.connection == connection);
        mine.next().map(|used| used.key)
    }

    pub fn uses(&self, key: &[u8; 16]) -> bool {
        let used = self.used.iter().filter_map(Cell::get);
        used.map(|used| used.key).any(|used| used == *key)
    }
}

fn take_if<T: Copy>(cell: &Cell<Option<T>>, is_it: impl FnOnce(&T) -> bool) -> Option<T> {
    let found = cell.get().filter(is_it);
    if found.is_some() {
        cell.set(None);
    }
    found
}

fn handle(low: u8, high: u8) -> Handle {
    [low, high & 0x0F]
}

fn outside(connection: Handle) -> ConnHandle {
    ConnHandle::new(u16::from_le_bytes(connection))
}

/// Makes the longer event for a new connection out of the short one. It has a place for the changing address
/// that the phone shows. The host replaces that by the real one if it knows the phone, but has to calculate
/// with the one that was shown when the phone pairs anew.
pub(crate) fn with_shown_address(short: &[u8], to: &mut [u8]) -> Result<usize, Error> {
    const LONGER: u8 = 10;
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
    let changes = kind == 1 && f >> 6 == 1;
    let start = [EVENT, LE, 31, LONGER, status, low, high, role, kind];
    to[..9].copy_from_slice(&start);
    to[9..15].copy_from_slice(&address);
    // The device shows its real address.
    to[15..21].fill(0);
    to[21..27].copy_from_slice(&if changes { address } else { [0; 6] });
    to[27..].copy_from_slice(rest);
    Ok(to.len())
}
