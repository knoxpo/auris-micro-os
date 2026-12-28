//! Where the sessions and the door meet. They run in two threads, so everything here is short, or waits.

use core::cell::RefCell;

use auris_bluetooth_device::{Device, Key, Link, Services};
use auris_pairing::{CODE_ANSWER, NAME_MAX};
use auris_protocol::{
    Verified,
    auris::{Reason, Role},
    limits,
};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::Instant;
use heapless::{String, Vec};
use zeroize::Zeroize;

/// Something that two threads share. Only copies of a few hundred bytes are made with it.
type Shared<T> = Mutex<CriticalSectionRawMutex, RefCell<T>>;
type Wake = Signal<CriticalSectionRawMutex, ()>;

/// The longest part of a proof that a phone sends today. A longer one is wrong.
pub(crate) const PROOF: usize = 66;
/// The most bytes of a Hello and of a Welcome.
type Hello = Vec<u8, { limits::HELLO }>;
type Welcome = Vec<u8, 16>;

/// Where the connected phones meet the [`Door`](crate::Door). There is one for the whole device, in a `static`:
///
/// ```ignore
/// static DESK: Desk = Desk::new();
/// ```
///
/// The phones are served in the thread of Bluetooth. The door checks proofs and writes to flash, and both take long, so
/// it runs in another thread that is less urgent.
pub struct Desk {
    seats: [Seat; limits::PHONES],
    pub(crate) door: Wake,
    device: Wake,
    facts: Shared<Facts>,
}

/// What the door tells Bluetooth.
struct Facts {
    /// In the places in which they are stored. Taken out by the device.
    keys: Option<[Option<Key>; auris_pairing::PHONES]>,
    roles: [Role; auris_pairing::PHONES],
    open_until: Option<Instant>,
    /// The device has not heard of `open_until` yet.
    is_new: bool,
    name: String<NAME_MAX>,
}

struct Seat {
    inner: Shared<Inner>,
    session: Wake,
}

pub(crate) struct Inner {
    /// The number of the connection, or 0 if nobody sits there.
    pub connection: u32,
    ask: Option<Ask>,
    /// The Bluetooth keys and the address that the connection of the last question uses.
    bond: [u8; Key::SIZE],
    reply: Option<Reply>,
    /// Filled together with [`Reply::Proved`].
    verified: Verified,
    /// The device does not know this phone any more.
    must_end: bool,
}

/// What a session wants from the door. One at a time.
pub(crate) struct Ask {
    pub what: What,
    /// Whether the connection has Bluetooth keys that can be stored.
    pub has_bond: bool,
    /// The place of a known phone with the same address, whose keys this connection does not use.
    pub taken: Option<usize>,
    /// The start of the connection. Both proofs cover it.
    pub hello: Hello,
    pub welcome: Welcome,
}

pub(crate) enum What {
    Prove(Vec<u8, PROOF>),
    SetName(String<NAME_MAX>),
    ForgetOthers,
}

pub(crate) enum Reply {
    Continue(Vec<u8, CODE_ANSWER>),
    Proved,
    Done,
    Refused { reason: Reason, wait_ms: u32 },
}

impl Default for Desk {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk {
    pub const fn new() -> Self {
        // Only to fill the list below.
        #[allow(clippy::declare_interior_mutable_const)]
        const SEAT: Seat = Seat {
            inner: Mutex::new(RefCell::new(Inner {
                connection: 0,
                ask: None,
                bond: [0; Key::SIZE],
                reply: None,
                verified: Verified::nobody(),
                must_end: false,
            })),
            session: Signal::new(),
        };
        Self {
            seats: [SEAT; limits::PHONES],
            door: Signal::new(),
            device: Signal::new(),
            facts: Mutex::new(RefCell::new(Facts {
                keys: None,
                roles: [Role::None; auris_pairing::PHONES],
                open_until: None,
                is_new: false,
                name: String::new(),
            })),
        }
    }

    /// Waits until the door is open and has told the device which phones it knows. **Call it before the first
    /// `advertise`.** A known phone that comes earlier is turned away, and may think that the device has forgotten it.
    ///
    /// If the door cannot open, because the flash does not work, this waits for ever.
    pub async fn ready<S: Services, L: Link>(&self, device: &Device<'_, S, L>) {
        device.take_new_keys();
        while !self.tell(device) {
            self.device.wait().await;
        }
    }

    /// Tells the device each time which phones it knows, and until when new ones may pair. Let it run beside the phones,
    /// for example with `join`. The program does not call `know` or `allow_pairing_until` itself then.
    pub async fn keep<S: Services, L: Link>(&self, device: &Device<'_, S, L>) -> ! {
        loop {
            self.tell(device);
            self.device.wait().await;
        }
    }

    /// Whether there was a list of phones.
    fn tell<S: Services, L: Link>(&self, device: &Device<'_, S, L>) -> bool {
        let (keys, open) = self.facts.lock(|facts| {
            let mut facts = facts.borrow_mut();
            let open = core::mem::take(&mut facts.is_new).then_some(facts.open_until);
            (facts.keys.take(), open)
        });
        if let Some(until) = open {
            // A time in the past closes it.
            device.allow_pairing_until(until.unwrap_or(Instant::MIN));
        }
        let has_keys = keys.is_some();
        if let Some(keys) = keys {
            device.know(keys);
        }
        has_keys
    }

    /// The name that the owner gave the device. Empty if there is none.
    pub fn name(&self) -> String<NAME_MAX> {
        self.facts.lock(|facts| facts.borrow().name.clone())
    }

    pub(crate) fn set_name(&self, name: &str) {
        self.facts.lock(|facts| {
            let name = String::try_from(name).unwrap_or_default();
            facts.borrow_mut().name = name;
        });
    }

    pub(crate) fn publish(
        &self,
        keys: [Option<Key>; auris_pairing::PHONES],
        roles: [Role; auris_pairing::PHONES],
    ) {
        self.facts.lock(|facts| {
            let mut facts = facts.borrow_mut();
            facts.keys = Some(keys);
            facts.roles = roles;
        });
        self.device.signal(());
    }

    pub(crate) fn open_until(&self, until: Option<Instant>) {
        let is_new = self.facts.lock(|facts| {
            let mut facts = facts.borrow_mut();
            let is_new = facts.open_until != until;
            facts.open_until = until;
            facts.is_new |= is_new;
            is_new
        });
        if is_new {
            self.device.signal(());
        }
    }

    pub(crate) fn role(&self, place: usize) -> Role {
        self.facts
            .lock(|facts| facts.borrow().roles.get(place).copied())
            .unwrap_or(Role::None)
    }

    pub(crate) fn seat<T>(&self, number: usize, look: impl FnOnce(&mut Inner) -> T) -> T {
        self.seats[number]
            .inner
            .lock(|inner| look(&mut inner.borrow_mut()))
    }

    // For the sessions.

    /// A place for a new connection, if one is free.
    pub(crate) fn sit(&self, connection: u32) -> Option<usize> {
        (0..limits::PHONES).find(|&n| {
            self.seats[n].session.reset();
            self.seat(n, |seat| {
                let is_free = seat.connection == 0;
                if is_free {
                    seat.connection = connection;
                }
                is_free
            })
        })
    }

    /// The connection has ended, or the session is gone. Clears the keys that nobody has taken.
    pub(crate) fn leave(&self, number: usize) {
        self.seat(number, |seat| {
            seat.connection = 0;
            seat.ask = None;
            seat.bond.zeroize();
            seat.reply = None;
            seat.verified.clear();
            seat.must_end = false;
        });
        self.door.signal(());
    }

    pub(crate) fn ask(&self, number: usize, ask: Ask, bond: Option<&Key>) {
        self.seat(number, |seat| {
            if let Some(bond) = bond {
                seat.bond = bond.to_bytes();
            }
            seat.ask = Some(ask);
        });
        self.door.signal(());
    }

    pub(crate) fn must_end(&self, number: usize) -> bool {
        self.seat(number, |seat| seat.must_end)
    }

    /// Whether the session has something to do.
    pub(crate) fn has_reply(&self, number: usize) -> bool {
        self.seat(number, |seat| seat.must_end || seat.reply.is_some())
    }

    /// The answer of the door. After a proof, `verified` is filled.
    pub(crate) fn reply(&self, number: usize, verified: &mut Verified) -> Option<Reply> {
        self.seat(number, |seat| {
            verified.take(&mut seat.verified);
            seat.reply.take()
        })
    }

    /// Waits until the door has done something for this session.
    pub(crate) async fn wait(&self, number: usize) {
        self.seats[number].session.wait().await;
    }

    // For the door.

    /// The next question, and the connection that asks. Its Bluetooth keys go to `bond`.
    pub(crate) fn question(&self, bond: &mut [u8; Key::SIZE]) -> Option<(usize, u32, Ask)> {
        (0..limits::PHONES).find_map(|n| {
            self.seat(n, |seat| {
                let ask = seat.ask.take()?;
                bond.copy_from_slice(&seat.bond);
                seat.bond.zeroize();
                Some((n, seat.connection, ask))
            })
        })
    }

    pub(crate) fn has_question(&self) -> bool {
        (0..limits::PHONES).any(|n| self.seat(n, |seat| seat.ask.is_some()))
    }

    /// Nobody hears it if the connection has ended meanwhile. `verified` is empty afterwards.
    pub(crate) fn answer(
        &self,
        number: usize,
        connection: u32,
        reply: Reply,
        verified: &mut Verified,
    ) {
        self.seat(number, |seat| {
            if seat.connection == connection {
                seat.verified.take(verified);
                seat.reply = Some(reply);
            }
        });
        verified.clear();
        self.seats[number].session.signal(());
    }

    pub(crate) fn end(&self, number: usize, connection: u32) {
        self.seat(number, |seat| {
            seat.must_end |= seat.connection == connection && connection != 0;
        });
        self.seats[number].session.signal(());
    }

    /// Whether a connection that has to end is still there.
    pub(crate) fn is_ending(&self) -> bool {
        (0..limits::PHONES).any(|n| self.seat(n, |seat| seat.must_end))
    }
}
